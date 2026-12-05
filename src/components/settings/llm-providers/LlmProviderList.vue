<template>
  <div class="flex min-h-0 flex-col">
    <div class="mb-3 flex shrink-0 flex-wrap items-center gap-2">
      <h3 class="min-w-0 flex-1 truncate text-base font-semibold text-(--ink)">
        {{ $t("settings.llmProviders.list.title") }}
      </h3>
      <button type="button" class="stage-btn text-(--earned)" @click="restartApp">
        <RotateCw :size="15" />
        {{ $t("settings.llmProviders.list.restartApp") }}
      </button>
      <div class="relative">
        <button
          type="button"
          class="stage-btn-primary"
          :aria-expanded="addMenuOpen"
          @click="addMenuOpen = !addMenuOpen"
        >
          <Plus :size="15" />
          {{ $t("settings.llmProviders.list.addModel") }}
        </button>
        <div
          v-if="addMenuOpen"
          class="absolute right-0 z-20 mt-1 flex min-w-40 flex-col overflow-hidden rounded-lg border border-(--rule) bg-(--note) py-1 shadow-lg backdrop-blur"
        >
          <button
            v-for="kind in addKinds"
            :key="kind.key"
            type="button"
            class="px-4 py-2 text-left text-sm text-(--muted) transition-colors hover:bg-white/10 hover:text-(--ink)"
            @click="startAdd(kind.key)"
          >
            {{ kind.label }}
          </button>
        </div>
      </div>
    </div>

    <div class="min-h-0 flex-1 space-y-6 pe-1" :class="scrollAreaClass">
      <GlassSection v-for="group in groups" :key="group.key" :title="group.label" bare>
        <p v-if="group.items.length === 0" class="px-1 text-sm text-(--muted)">
          {{ $t("settings.llmProviders.list.groupEmpty") }}
        </p>
        <div v-else class="space-y-2">
          <ProviderCard
            v-for="item in group.items"
            :key="item.id"
            v-bind="item.card"
            :selected="selectedId === item.id"
            @edit="item.edit"
            @test="item.test"
            @remove="item.remove"
          />
        </div>
      </GlassSection>
    </div>

    <!-- 用途分配 -->
    <section
      class="mt-4 max-h-[45%] shrink-0 border-t border-(--rule) pt-4"
      :class="scrollAreaClass"
    >
      <h3 class="stage-caption">{{ $t("settings.llmProviders.role.title") }}</h3>
      <div class="grid grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-3">
        <div
          v-for="row in roleRows"
          :key="row.kind === 'llm' ? row.role : row.kind"
          class="flex flex-col gap-1.5"
        >
          <div class="flex min-h-5 items-center justify-between gap-2 px-0.5">
            <span class="truncate text-xs font-medium text-(--muted)">{{ row.label }}</span>
            <button
              v-if="row.kind === 'llm' && row.tier"
              type="button"
              class="grid size-5 shrink-0 place-items-center rounded-full border border-(--rule) text-(--muted) transition-colors hover:text-(--ink) aria-pressed:border-(--stage-accent)/60 aria-pressed:bg-(--stage-accent)/20 aria-pressed:text-(--stage-accent)"
              :aria-pressed="store.godAgentThinking[row.tier]"
              :title="$t('settings.llmProviders.role.thinking')"
              @click="onThinkingToggle(row.tier)"
            >
              <Brain :size="11" />
            </button>
          </div>
          <select
            v-if="row.kind === 'llm'"
            :value="store.roles[row.role] ?? ''"
            class="stage-field cursor-pointer py-2"
            :aria-label="row.label"
            @change="onRoleChange(row.role, ($event.target as HTMLSelectElement).value)"
          >
            <option value="">{{ row.emptyLabel }}</option>
            <option v-for="p in row.options" :key="p.id" :value="p.id">
              {{ p.label || p.model || $t("settings.llmProviders.list.unnamed") }}
            </option>
          </select>
          <select
            v-else-if="row.kind === 'image'"
            :value="imageActiveId ?? ''"
            :disabled="imageProfiles.length === 0"
            class="stage-field cursor-pointer py-2"
            :aria-label="row.label"
            @change="onImageRoleChange($event)"
          >
            <option v-if="imageProfiles.length === 0" value="">
              {{ $t("settings.llmProviders.role.notSet") }}
            </option>
            <option v-for="item in imageProfiles" :key="item.id" :value="item.id">
              {{ item.label }}
            </option>
          </select>
          <select v-else disabled class="stage-field py-2" :aria-label="row.label">
            <option>{{ $t("settings.llmProviders.role.comingSoon") }}</option>
          </select>
        </div>
      </div>
    </section>

    <p
      v-if="message"
      class="mt-3 shrink-0 text-xs"
      :class="messageError ? 'text-red-300' : 'text-(--improved)'"
    >
      {{ message }}
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import { relaunch } from "@tauri-apps/plugin-process";
import { Brain, Plus, RotateCw } from "@lucide/vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import { useLlmProvidersStore } from "@/stores/modules/llm-providers";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import type { ImageProfile } from "@/api/services/image-generation";
import type {
  GodTier,
  LlmCategory,
  LlmProviderConfig,
  LlmRole,
} from "@/api/services/llm-providers";
import ProviderCard from "./ProviderCard.vue";
import { scrollAreaClass, type ProviderPanel } from "./shared";

defineProps<{ selectedId: string | null }>();
const emit = defineEmits<{ open: [panel: ProviderPanel]; removed: [id: string] }>();

const store = useLlmProvidersStore();
const imageStore = useImageProvidersStore();
const { data: imageData } = storeToRefs(imageStore);
const dialog = useDialogStore();
const { t } = useI18n();

const llmOnly = computed(() => store.providers.filter((p) => (p.category ?? "llm") === "llm"));
const mediaOnly = computed(() => store.providers.filter((p) => p.category === "media"));

const imageProfiles = computed(() => imageData.value?.library.profiles ?? []);
const imageActiveId = computed(() => imageData.value?.library.active_id ?? null);

const roleBadgeClass = {
  chat: "text-(--improved)",
  translate: "text-(--cool)",
  god: "text-(--binding)",
  vision: "text-(--earned)",
  audio: "text-(--troubled)",
  image: "text-(--rose)",
};
const badgeStyles: Record<LlmRole, [string, string]> = {
  chat: ["settings.llmProviders.role.chat", roleBadgeClass.chat],
  translate: ["settings.llmProviders.role.translate", roleBadgeClass.translate],
  god_agent_basic: ["settings.llmProviders.role.godAgentBasic", roleBadgeClass.god],
  god_agent_medium: ["settings.llmProviders.role.godAgentMedium", roleBadgeClass.god],
  god_agent: ["settings.llmProviders.role.godAgentAdvanced", roleBadgeClass.god],
  vision: ["settings.llmProviders.role.vision", roleBadgeClass.vision],
  audio: ["settings.llmProviders.role.audio", roleBadgeClass.audio],
};

function roleBadges(id: string) {
  return (Object.keys(badgeStyles) as LlmRole[])
    .filter((role) => store.roles[role] === id)
    .map((role) => ({ label: t(badgeStyles[role][0]), className: badgeStyles[role][1] }));
}

function llmItem(p: LlmProviderConfig) {
  return {
    id: p.id,
    card: {
      label: p.label || t("settings.llmProviders.list.unnamed"),
      tag: p.provider,
      model: p.model || t("settings.llmProviders.list.modelNotSet"),
      badges: roleBadges(p.id),
    },
    edit: () => openEdit(p),
    test: () => emit("open", { kind: "test", provider: p }),
    remove: () => removeProvider(p),
  };
}

function imageItem(item: ImageProfile) {
  return {
    id: item.id,
    card: {
      label: item.label,
      tag: item.settings.provider,
      model: item.settings.model || t("imageGeneration.autoModel"),
      badges:
        item.id === imageActiveId.value
          ? [{ label: t("settings.llmProviders.role.image"), className: roleBadgeClass.image }]
          : [],
    },
    edit: () => openImage("edit", item),
    test: () => openImage("test", item),
    remove: () => removeImageProfile(item),
  };
}

const groups = computed(() => [
  {
    key: "llm",
    label: t("settings.llmProviders.list.groupLlm"),
    items: llmOnly.value.map(llmItem),
  },
  {
    key: "media",
    label: t("settings.llmProviders.list.groupMedia"),
    items: mediaOnly.value.map(llmItem),
  },
  {
    key: "image",
    label: t("settings.llmProviders.list.groupImage"),
    items: imageProfiles.value.map(imageItem),
  },
]);

const addMenuOpen = ref(false);
const addKinds = computed(() => [
  { key: "llm" as const, label: t("settings.llmProviders.list.addLlm") },
  { key: "image" as const, label: t("settings.llmProviders.list.addImage") },
  { key: "media" as const, label: t("settings.llmProviders.list.addMedia") },
]);

type RoleRow =
  | {
      kind: "llm";
      role: LlmRole;
      label: string;
      emptyLabel: string;
      options: LlmProviderConfig[];
      tier?: GodTier;
    }
  | { kind: "image" | "video"; label: string };

const roleRows = computed<RoleRow[]>(() => {
  const follow = t("settings.llmProviders.role.followChat");
  const upper = t("settings.llmProviders.role.followUpperTier");
  const llmRow = (
    role: LlmRole,
    labelKey: string,
    emptyLabel: string,
    options: LlmProviderConfig[],
    tier?: GodTier,
  ): RoleRow => ({ kind: "llm", role, label: t(labelKey), emptyLabel, options, tier });
  return [
    llmRow(
      "chat",
      "settings.llmProviders.role.chatModel",
      t("settings.llmProviders.role.notSelected"),
      llmOnly.value,
    ),
    llmRow("translate", "settings.llmProviders.role.translateModel", follow, llmOnly.value),
    llmRow("vision", "settings.llmProviders.role.visionModel", follow, store.providers),
    llmRow(
      "audio",
      "settings.llmProviders.role.audioModel",
      t("settings.llmProviders.role.notSet"),
      mediaOnly.value,
    ),
    { kind: "image", label: t("settings.llmProviders.role.imageModel") },
    { kind: "video", label: t("settings.llmProviders.role.videoModel") },
    llmRow(
      "god_agent_basic",
      "settings.llmProviders.role.godAgentBasic",
      upper,
      llmOnly.value,
      "basic",
    ),
    llmRow(
      "god_agent_medium",
      "settings.llmProviders.role.godAgentMedium",
      upper,
      llmOnly.value,
      "medium",
    ),
    llmRow(
      "god_agent",
      "settings.llmProviders.role.godAgentAdvanced",
      follow,
      llmOnly.value,
      "advanced",
    ),
  ];
});

const message = ref("");
const messageError = ref(false);

function showMessage(text: string, isError = false) {
  message.value = text;
  messageError.value = isError;
}

function showRoleError(e: unknown) {
  showMessage(t("settings.llmProviders.msg.switchFailed", { error: e }), true);
}

function openEdit(provider: LlmProviderConfig) {
  emit("open", { kind: "edit", provider, category: provider.category ?? "llm" });
}

function openImage(mode: "edit" | "test", item: ImageProfile | null) {
  emit("open", { kind: "image", mode, item });
}

function startAdd(kind: LlmCategory | "image") {
  addMenuOpen.value = false;
  if (kind === "image") openImage("edit", null);
  else emit("open", { kind: "edit", provider: null, category: kind });
}

async function removeProvider(p: LlmProviderConfig) {
  const name = p.label || p.model || t("settings.llmProviders.list.unnamed");
  if (!confirm(t("settings.llmProviders.msg.confirmDelete", { name }))) return;
  try {
    await store.deleteProvider(p.id);
    showMessage(t("settings.llmProviders.msg.deleted"));
    emit("removed", p.id);
  } catch (e) {
    showMessage(t("settings.llmProviders.msg.deleteFailed", { error: e }), true);
  }
}

async function removeImageProfile(item: ImageProfile) {
  const next =
    item.id === imageActiveId.value ? imageProfiles.value.find((p) => p.id !== item.id) : null;
  const text =
    t("imageGeneration.deleteConfirm", { name: item.label }) +
    (next ? " " + t("imageGeneration.nextDefault", { name: next.label }) : "");
  if (!(await dialog.confirm(text))) return;
  try {
    await imageStore.change({ action: "delete", id: item.id });
    emit("removed", item.id);
  } catch (e) {
    showRoleError(e);
  }
}

async function onRoleChange(role: LlmRole, value: string) {
  try {
    await store.assignRole(role, value || null);
    showMessage(t("settings.llmProviders.msg.roleSwitched"));
  } catch (e) {
    showRoleError(e);
    console.error(`Failed to set ${role} role:`, e);
  }
}

async function onImageRoleChange(event: Event) {
  const select = event.target as HTMLSelectElement;
  try {
    await imageStore.change({ action: "select", id: select.value });
    showMessage(t("settings.llmProviders.msg.roleSwitched"));
  } catch (e) {
    select.value = imageActiveId.value ?? "";
    showRoleError(e);
  }
}

async function onThinkingToggle(tier: GodTier) {
  try {
    await store.setThinking(tier, !store.godAgentThinking[tier]);
    showMessage(t("settings.llmProviders.msg.roleSwitched"));
  } catch (e) {
    showRoleError(e);
  }
}

async function restartApp() {
  try {
    await relaunch();
  } catch (e) {
    console.error("重启失败:", e);
  }
}

onMounted(() => {
  imageStore.load().catch((e) => console.error("加载生图供应商失败:", e));
  store.load();
});
</script>
