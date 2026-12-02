<template>
  <div class="flex h-full min-h-0 flex-1 overflow-hidden">
    <section
      v-show="!ui.isNarrowScreen || !panel"
      class="flex min-h-0 min-w-0 flex-col"
      :class="!ui.isNarrowScreen && panel ? 'w-[45%] border-r border-white/10 pr-4' : 'w-full'"
    >
      <header class="mb-4 flex shrink-0 items-center justify-between gap-3">
        <h3 class="text-base font-semibold text-white">{{ t("imageGeneration.configured") }}</h3>
        <button
          type="button"
          class="bg-brand hover:bg-brand/80 rounded-lg px-4 py-2 text-sm font-medium text-white"
          :disabled="busy || !data"
          @click="edit()"
        >
          + {{ t("imageGeneration.addProvider") }}
        </button>
      </header>
      <p v-if="!data" class="text-sm text-white/60">
        {{ loadError || t("imageGeneration.loading") }}
      </p>
      <div v-else class="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto">
        <p v-if="!data.library.profiles.length" class="py-8 text-center text-white/60">
          {{ t("imageGeneration.noProvider") }}
        </p>
        <div
          v-for="item in data.library.profiles"
          :key="item.id"
          class="flex flex-wrap items-center gap-2 rounded-lg border border-white/10 bg-white/5 px-4 py-3.5 hover:border-white/20"
          :class="{ 'border-brand/40 bg-brand/5': panel && item.id === selectedId }"
        >
          <button
            type="button"
            class="min-w-0 flex-1 cursor-pointer text-left"
            :disabled="busy"
            @click="edit(item)"
          >
            <span class="flex flex-wrap items-center gap-2">
              <strong class="text-[15px] break-all text-white">{{ item.label }}</strong>
              <span class="bg-brand/20 text-brand rounded px-2 py-0.5 text-xs">{{
                item.settings.provider
              }}</span>
            </span>
            <span class="mt-1 block truncate text-sm text-white/55">{{
              item.settings.model || t("imageGeneration.autoModel")
            }}</span>
            <span
              v-if="item.id === data.library.active_id"
              class="mt-1.5 inline-block rounded-full border border-green-500/30 bg-green-500/20 px-2 py-0.5 text-xs text-green-300"
              >{{ t("imageGeneration.defaultBadge") }}</span
            >
          </button>
          <div class="flex flex-wrap gap-1">
            <button type="button" class="btn-sm btn-sm-ghost" :disabled="busy" @click="edit(item)">
              {{ t("settings.llmProviders.action.edit") }}
            </button>
            <button type="button" class="btn-sm btn-sm-ghost" :disabled="busy" @click="test(item)">
              {{ t("settings.llmProviders.action.test") }}
            </button>
            <button
              type="button"
              class="btn-sm btn-sm-ghost hover:text-red-300"
              :disabled="busy"
              @click="remove(item)"
            >
              {{ t("settings.llmProviders.action.delete") }}
            </button>
          </div>
        </div>
      </div>
      <p v-if="error && !panel" role="alert" class="mt-2 text-sm text-red-300">{{ error }}</p>
      <footer
        v-if="data?.library.profiles.length"
        class="mt-4 shrink-0 border-t border-white/10 pt-4"
      >
        <label class="grid max-w-sm gap-1.5 text-xs font-medium text-white/60">
          {{ t("imageGeneration.defaultProvider") }}
          <select
            class="glass-input select-dark"
            :value="data.library.active_id"
            :disabled="busy"
            @change="selectDefault"
          >
            <option v-for="item in data.library.profiles" :key="item.id" :value="item.id">
              {{ item.label }}
            </option>
          </select>
        </label>
      </footer>
    </section>

    <section
      v-if="panel && data"
      class="flex min-h-0 min-w-0 flex-1 flex-col"
      :class="{ 'pl-4': !ui.isNarrowScreen }"
    >
      <header class="mb-4 flex shrink-0 items-center justify-between gap-2">
        <h3 class="text-base font-semibold text-white">
          {{
            panel === "test"
              ? t("imageGeneration.catalogTest", { name: testLabel })
              : t(draft?.id ? "imageGeneration.editProvider" : "imageGeneration.addProvider")
          }}
        </h3>
        <button
          type="button"
          class="btn-icon btn-icon-primary"
          :aria-label="t('common.close')"
          :disabled="busy"
          @click="close"
        >
          <X :size="17" />
        </button>
      </header>
      <div v-if="panel === 'edit' && draft" class="min-h-0 flex-1 space-y-4 overflow-y-auto pr-2">
        <ToolField :label="t('settings.llmProviders.form.label')">
          <ToolInput
            v-model="draft.label"
            :disabled="busy"
            :aria-label="t('settings.llmProviders.form.label')"
          />
        </ToolField>
        <ImageGenerationConfig
          :key="draft.id ?? 'new'"
          v-model="draft.settings"
          :providers="data.providers"
          :defaults="data.defaults"
          :disabled="busy"
        />
      </div>
      <div v-else class="min-h-0 flex-1 overflow-y-auto text-sm">
        <p v-if="testing" class="text-white/60">{{ t("imageGeneration.loading") }}</p>
        <template v-if="catalog">
          <p>{{ t("imageGeneration.catalogCount", { count: catalog.models.length }) }}</p>
          <p v-if="catalog.warning" class="mt-2 text-amber-200">{{ catalog.warning }}</p>
          <ul class="mt-3 space-y-1 text-white/75">
            <li v-for="model in catalog.models" :key="model">{{ model }}</li>
          </ul>
        </template>
      </div>
      <p v-if="error" role="alert" class="mt-2 text-sm text-red-300">{{ error }}</p>
      <footer
        v-if="panel === 'edit'"
        class="mt-3 flex shrink-0 justify-end gap-2 border-t border-white/10 pt-3"
      >
        <button type="button" class="btn-sm btn-sm-ghost" :disabled="busy" @click="close">
          {{ t("common.cancel") }}
        </button>
        <button
          type="button"
          class="btn-sm-primary"
          :disabled="busy || !draft?.label.trim()"
          @click="save"
        >
          {{ t("common.save") }}
        </button>
      </footer>
    </section>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref, toRaw } from "vue";
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import { X } from "@lucide/vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import {
  listImageModels,
  type ImageModelCatalog,
  type ImageGenerationSettings,
  type ImageProfile,
  type ImageProfileChange,
} from "@/api/services/image-generation";
import ImageGenerationConfig from "@/components/settings/image-generation/ImageGenerationConfig.vue";
import ToolField from "@/components/settings/tools/fields/ToolField.vue";
import ToolInput from "@/components/settings/tools/fields/ToolInput.vue";

const { t } = useI18n();
const ui = useUIStore();
const dialog = useDialogStore();
const store = useImageProvidersStore();
const { data } = storeToRefs(store);
const panel = ref<"edit" | "test" | null>(null);
const selectedId = ref<string | null>(null);
const draft = ref<{ id: string | null; label: string; settings: ImageGenerationSettings } | null>(
  null,
);
const busy = ref(false);
const error = ref("");
const loadError = ref("");
const testLabel = ref("");
const testing = ref(false);
const catalog = ref<ImageModelCatalog | null>(null);
let request = 0;

onMounted(async () => {
  try {
    await store.load();
  } catch (cause) {
    loadError.value = String(cause);
  }
});
function close() {
  request++;
  selectedId.value = null;
  panel.value = null;
  draft.value = null;
  error.value = "";
}
function edit(item?: ImageProfile) {
  if (!data.value) return;
  close();
  selectedId.value = item?.id ?? null;
  draft.value = {
    id: selectedId.value,
    label: item?.label ?? "",
    settings: structuredClone(toRaw(item?.settings ?? data.value.defaults)),
  };
  panel.value = "edit";
}
async function apply(change: ImageProfileChange) {
  if (busy.value) return false;
  busy.value = true;
  error.value = "";
  try {
    await store.change(change);
    return true;
  } catch (cause) {
    error.value = String(cause);
    return false;
  } finally {
    busy.value = false;
  }
}
async function save() {
  if (!draft.value) return;
  if (await apply({ action: "save", ...draft.value })) close();
}
async function selectDefault(event: Event) {
  const select = event.target as HTMLSelectElement;
  if (!(await apply({ action: "select", id: select.value })))
    select.value = data.value?.library.active_id ?? "";
}
async function remove(item: ImageProfile) {
  const next =
    item.id === data.value?.library.active_id
      ? data.value.library.profiles.find((p) => p.id !== item.id)
      : null;
  const message =
    t("imageGeneration.deleteConfirm", { name: item.label }) +
    (next ? " " + t("imageGeneration.nextDefault", { name: next.label }) : "");
  if (!(await dialog.confirm(message))) return;
  if ((await apply({ action: "delete", id: item.id })) && selectedId.value === item.id) close();
}
async function test(item: ImageProfile) {
  close();
  const current = request;
  selectedId.value = item.id;
  panel.value = "test";
  testLabel.value = item.label;
  testing.value = true;
  catalog.value = null;
  try {
    const result = await listImageModels(item.settings, true);
    if (request === current) catalog.value = result;
  } catch (cause) {
    if (request === current) error.value = String(cause);
  } finally {
    if (request === current) testing.value = false;
  }
}
</script>
