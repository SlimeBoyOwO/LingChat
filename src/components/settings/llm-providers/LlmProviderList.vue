<template>
  <div class="flex min-h-0 flex-col">
    <div
      data-setting-anchor="llm-list"
      class="mb-4 flex shrink-0 items-center justify-between rounded-lg"
    >
      <h3 class="text-base font-semibold text-white">
        {{ $t("settings.llmProviders.list.title") }}
      </h3>
      <div class="flex items-center gap-2">
        <button
          class="flex items-center gap-1.5 rounded-lg border border-amber-500/30 bg-amber-500/20 px-4 py-2 text-sm font-medium text-amber-300 transition-colors hover:bg-amber-500/30"
          @click="restartApp"
        >
          <svg
            class="h-4 w-4"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            viewBox="0 0 24 24"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15"
            />
          </svg>
          {{ $t("settings.llmProviders.list.restartApp") }}
        </button>
        <div class="relative">
          <button
            data-setting-anchor="llm-add"
            class="bg-brand hover:bg-brand/80 rounded-lg px-4 py-2 text-sm font-medium text-white transition-colors"
            @click="addMenuOpen = !addMenuOpen"
          >
            + {{ $t("settings.llmProviders.list.addModel") }}
          </button>
          <div
            v-if="addMenuOpen"
            class="absolute right-0 z-20 mt-1 flex min-w-40 flex-col overflow-hidden rounded-lg border border-white/15 bg-gray-800 py-1 shadow-lg"
          >
            <button
              v-for="kind in addKinds"
              :key="kind.key"
              class="px-4 py-2 text-left text-sm text-white/80 hover:bg-white/10 hover:text-white"
              @click="startAdd(kind.key)"
            >
              {{ kind.label }}
            </button>
          </div>
        </div>
      </div>
    </div>

    <div class="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto">
      <section v-for="group in llmGroups" :key="group.key" class="flex flex-col gap-2">
        <h4 class="text-xs font-medium tracking-wide text-white/50">{{ group.label }}</h4>
        <p v-if="group.items.length === 0" class="px-1 text-sm text-white/30">
          {{ $t("settings.llmProviders.list.groupEmpty") }}
        </p>
        <div
          v-for="p in group.items"
          :key="p.id"
          :data-setting-anchor="`llm-provider-${p.id}`"
          class="flex cursor-pointer items-center gap-3 rounded-lg border border-white/10 bg-white/5 px-4 py-3.5 transition-colors hover:border-white/20"
          :class="{ 'border-brand/40 bg-brand/5': selectedId === p.id }"
          @click="openEdit(p)"
        >
          <div class="min-w-0 flex-1">
            <div class="mb-1 flex items-center gap-2">
              <span class="truncate text-[15px] font-semibold text-white">{{
                p.label || $t("settings.llmProviders.list.unnamed")
              }}</span>
              <span class="bg-brand/20 text-brand/90 rounded px-2 py-0.5 text-xs">{{
                p.provider
              }}</span>
            </div>
            <div class="truncate text-sm text-white/40">
              {{ p.model || $t("settings.llmProviders.list.modelNotSet") }}
            </div>
            <div class="mt-1.5 flex flex-wrap gap-1.5">
              <span
                v-for="badge in roleBadges(p.id)"
                :key="badge.role"
                class="rounded-full border px-2 py-0.5 text-xs"
                :class="badge.className"
                >{{ badge.label }}</span
              >
            </div>
          </div>
          <div class="flex shrink-0 gap-1" @click.stop>
            <button
              :class="actionClass"
              class="hover:bg-white/20 hover:text-white"
              @click="openEdit(p)"
            >
              {{ $t("settings.llmProviders.action.edit") }}
            </button>
            <button
              :class="actionClass"
              class="hover:bg-blue-500/20 hover:text-blue-300"
              @click="emit('open', { kind: 'test', provider: p })"
            >
              {{ $t("settings.llmProviders.action.test") }}
            </button>
            <button
              :class="actionClass"
              class="hover:bg-red-500/20 hover:text-red-300"
              @click="removeProvider(p)"
            >
              {{ $t("settings.llmProviders.action.delete") }}
            </button>
          </div>
        </div>
      </section>

      <section class="flex flex-col gap-2">
        <h4 class="text-xs font-medium tracking-wide text-white/50">
          {{ $t("settings.llmProviders.list.groupImage") }}
        </h4>
        <p v-if="imageProfiles.length === 0" class="px-1 text-sm text-white/30">
          {{ $t("settings.llmProviders.list.groupEmpty") }}
        </p>
        <div
          v-for="item in imageProfiles"
          :key="item.id"
          :data-setting-anchor="`llm-image-${item.id}`"
          class="flex cursor-pointer items-center gap-3 rounded-lg border border-white/10 bg-white/5 px-4 py-3.5 transition-colors hover:border-white/20"
          :class="{ 'border-brand/40 bg-brand/5': selectedId === item.id }"
          @click="openImage('edit', item)"
        >
          <div class="min-w-0 flex-1">
            <div class="mb-1 flex items-center gap-2">
              <span class="truncate text-[15px] font-semibold text-white">{{ item.label }}</span>
              <span class="bg-brand/20 text-brand/90 rounded px-2 py-0.5 text-xs">{{
                item.settings.provider
              }}</span>
            </div>
            <div class="truncate text-sm text-white/40">
              {{ item.settings.model || $t("imageGeneration.autoModel") }}
            </div>
            <div v-if="item.id === imageActiveId" class="mt-1.5 flex flex-wrap gap-1.5">
              <span
                class="rounded-full border border-pink-500/30 bg-pink-500/20 px-2 py-0.5 text-xs text-pink-300"
                >{{ $t("settings.llmProviders.role.image") }}</span
              >
            </div>
          </div>
          <div class="flex shrink-0 gap-1" @click.stop>
            <button
              :class="actionClass"
              class="hover:bg-white/20 hover:text-white"
              @click="openImage('edit', item)"
            >
              {{ $t("settings.llmProviders.action.edit") }}
            </button>
            <button
              :class="actionClass"
              class="hover:bg-blue-500/20 hover:text-blue-300"
              @click="openImage('test', item)"
            >
              {{ $t("settings.llmProviders.action.test") }}
            </button>
            <button
              :class="actionClass"
              class="hover:bg-red-500/20 hover:text-red-300"
              @click="removeImageProfile(item)"
            >
              {{ $t("settings.llmProviders.action.delete") }}
            </button>
          </div>
        </div>
      </section>
    </div>

    <!-- 角色指派 -->
    <div class="mt-4 max-h-[45%] shrink-0 overflow-y-auto border-t border-white/10 pt-4">
      <div class="grid grid-cols-2 gap-4 lg:grid-cols-5">
        <div
          v-for="row in roleRows"
          :key="row.kind === 'llm' ? row.role : row.kind"
          :data-setting-anchor="
            row.kind === 'llm' ? `llm-role-${row.role}` : `llm-role-${row.kind}`
          "
          class="flex flex-col gap-1.5 rounded-lg"
        >
          <div class="flex items-center justify-between gap-2">
            <label class="text-xs font-medium text-white/60">{{ row.label }}</label>
            <button
              v-if="row.kind === 'llm' && row.tier"
              type="button"
              class="rounded-full border px-2 py-0.5 text-[9px] transition-colors"
              :class="
                store.godAgentThinking[row.tier]
                  ? 'border-brand/40 bg-brand/20 text-brand'
                  : 'border-white/15 bg-white/5 text-white/40 hover:text-white/70'
              "
              @click="onThinkingToggle(row.tier)"
            >
              <Loader :size="9" :title="$t('settings.llmProviders.role.thinking')"></Loader>
            </button>
          </div>
          <div class="relative">
            <select
              v-if="row.kind === 'llm'"
              :value="store.roles[row.role] ?? ''"
              :class="selectClass"
              @change="onRoleChange(row.role, ($event.target as HTMLSelectElement).value)"
            >
              <option value="" class="bg-gray-800 text-white">{{ row.emptyLabel }}</option>
              <option
                v-for="p in row.options"
                :key="p.id"
                :value="p.id"
                class="bg-gray-800 text-white"
              >
                {{ p.label || p.model || $t("settings.llmProviders.list.unnamed") }}
              </option>
            </select>
            <select
              v-else-if="row.kind === 'image'"
              :value="imageActiveId ?? ''"
              :disabled="imageProfiles.length === 0"
              :class="selectClass"
              @change="onImageRoleChange($event)"
            >
              <option v-if="imageProfiles.length === 0" value="" class="bg-gray-800 text-white">
                {{ $t("settings.llmProviders.role.notSet") }}
              </option>
              <option
                v-for="item in imageProfiles"
                :key="item.id"
                :value="item.id"
                class="bg-gray-800 text-white"
              >
                {{ item.label }}
              </option>
            </select>
            <select v-else disabled :class="selectClass">
              <option>{{ $t("settings.llmProviders.role.comingSoon") }}</option>
            </select>
            <SelectChevron />
          </div>
        </div>
      </div>
    </div>

    <p
      v-if="message"
      class="mt-3 shrink-0 text-xs"
      :class="messageError ? 'text-red-400' : 'text-green-400'"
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
import { selectClass, SelectChevron, type ProviderPanel } from "./shared";
import { Loader } from "@lucide/vue";

defineProps<{ selectedId: string | null }>();
const emit = defineEmits<{ open: [panel: ProviderPanel]; removed: [id: string] }>();

const store = useLlmProvidersStore();
const imageStore = useImageProvidersStore();
const { data: imageData } = storeToRefs(imageStore);
const dialog = useDialogStore();
const { t } = useI18n();

const actionClass = "rounded-lg bg-white/10 px-3 py-1.5 text-sm text-white/70 transition-colors";

const llmOnly = computed(() => store.providers.filter((p) => (p.category ?? "llm") === "llm"));
const mediaOnly = computed(() => store.providers.filter((p) => p.category === "media"));
const llmGroups = computed(() => [
  { key: "llm", label: t("settings.llmProviders.list.groupLlm"), items: llmOnly.value },
  { key: "media", label: t("settings.llmProviders.list.groupMedia"), items: mediaOnly.value },
]);

const imageProfiles = computed(() => imageData.value?.library.profiles ?? []);
const imageActiveId = computed(() => imageData.value?.library.active_id ?? null);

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

const purpleBadge = "border-purple-500/30 bg-purple-500/20 text-purple-300";
const badgeStyles: Record<LlmRole, [string, string]> = {
  chat: ["settings.llmProviders.role.chat", "border-green-500/30 bg-green-500/20 text-green-300"],
  translate: [
    "settings.llmProviders.role.translate",
    "border-blue-500/30 bg-blue-500/20 text-blue-300",
  ],
  god_agent_basic: ["settings.llmProviders.role.godAgentBasic", purpleBadge],
  god_agent_medium: ["settings.llmProviders.role.godAgentMedium", purpleBadge],
  god_agent: ["settings.llmProviders.role.godAgentAdvanced", purpleBadge],
  vision: [
    "settings.llmProviders.role.vision",
    "border-orange-500/30 bg-orange-500/20 text-orange-300",
  ],
  audio: ["settings.llmProviders.role.audio", "border-cyan-500/30 bg-cyan-500/20 text-cyan-300"],
};

function roleBadges(id: string) {
  return (Object.keys(badgeStyles) as LlmRole[])
    .filter((role) => store.roles[role] === id)
    .map((role) => ({ role, label: t(badgeStyles[role][0]), className: badgeStyles[role][1] }));
}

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
