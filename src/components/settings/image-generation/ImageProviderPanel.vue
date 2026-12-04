<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <header class="mb-4 flex shrink-0 items-center justify-between gap-2">
      <h3 class="text-base font-semibold text-white">
        {{
          mode === "test"
            ? t("imageGeneration.catalogTest", { name: item?.label ?? "" })
            : t(item ? "imageGeneration.editProvider" : "imageGeneration.addProvider")
        }}
      </h3>
      <button
        type="button"
        class="btn-icon btn-icon-primary"
        :aria-label="t('common.close')"
        :disabled="busy"
        @click="emit('close')"
      >
        <X :size="17" />
      </button>
    </header>
    <div v-if="mode === 'edit' && draft" class="min-h-0 flex-1 space-y-4 overflow-y-auto pr-2">
      <ToolField :label="t('settings.llmProviders.form.label')">
        <ToolInput
          v-model="draft.label"
          :disabled="busy"
          :aria-label="t('settings.llmProviders.form.label')"
        />
      </ToolField>
      <ImageGenerationConfig
        v-if="data"
        :key="draft.id ?? 'new'"
        v-model="draft.settings"
        :providers="data.providers"
        :defaults="data.defaults"
        :disabled="busy"
      />
    </div>
    <div v-else-if="mode === 'test'" class="min-h-0 flex-1 overflow-y-auto text-sm">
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
      v-if="mode === 'edit'"
      class="mt-3 flex shrink-0 justify-end gap-2 border-t border-white/10 pt-3"
    >
      <button type="button" class="btn-sm btn-sm-ghost" :disabled="busy" @click="emit('close')">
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
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref, toRaw } from "vue";
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import { X } from "@lucide/vue";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import {
  listImageModels,
  type ImageModelCatalog,
  type ImageGenerationSettings,
  type ImageProfile,
} from "@/api/services/image-generation";
import ImageGenerationConfig from "@/components/settings/image-generation/ImageGenerationConfig.vue";
import ToolField from "@/components/settings/tools/fields/ToolField.vue";
import ToolInput from "@/components/settings/tools/fields/ToolInput.vue";

const props = defineProps<{ item: ImageProfile | null; mode: "edit" | "test" }>();
const emit = defineEmits<{ close: [] }>();

const { t } = useI18n();
const store = useImageProvidersStore();
const { data } = storeToRefs(store);
const draft = ref<{ id: string | null; label: string; settings: ImageGenerationSettings } | null>(
  null,
);
const busy = ref(false);
const error = ref("");
const testing = ref(false);
const catalog = ref<ImageModelCatalog | null>(null);

onMounted(async () => {
  try {
    if (!data.value) await store.load();
  } catch (cause) {
    error.value = String(cause);
    return;
  }
  if (props.mode === "test") return void test();
  if (!data.value) return;
  draft.value = {
    id: props.item?.id ?? null,
    label: props.item?.label ?? "",
    settings: structuredClone(toRaw(props.item?.settings ?? data.value.defaults)),
  };
});

async function save() {
  if (!draft.value || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await store.change({ action: "save", ...draft.value });
    emit("close");
  } catch (cause) {
    error.value = String(cause);
  } finally {
    busy.value = false;
  }
}

async function test() {
  if (!props.item) return;
  testing.value = true;
  try {
    catalog.value = await listImageModels(props.item.settings, true);
  } catch (cause) {
    error.value = String(cause);
  } finally {
    testing.value = false;
  }
}
</script>
