<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <ProviderPanelHeader :title="title" :disabled="busy" @close="emit('close')" />
    <div v-if="mode === 'edit' && draft" class="min-h-0 flex-1 pe-1" :class="scrollAreaClass">
      <ImageGenerationConfig
        v-if="data"
        :key="draft.id ?? 'new'"
        v-model="draft.settings"
        :providers="data.providers"
        :defaults="data.defaults"
        :disabled="busy"
      >
        <GlassRow :title="t('settings.llmProviders.form.label')" stack>
          <input
            v-model="draft.label"
            type="text"
            class="stage-field"
            :disabled="busy"
            :aria-label="t('settings.llmProviders.form.label')"
          />
        </GlassRow>
      </ImageGenerationConfig>
    </div>
    <div v-else-if="mode === 'test'" class="min-h-0 flex-1 pe-1 text-sm" :class="scrollAreaClass">
      <p v-if="testing" class="flex items-center gap-2 text-(--muted)">
        <LoaderCircle :size="16" class="animate-spin text-(--stage-accent)" />
        {{ t("imageGeneration.loading") }}
      </p>
      <template v-if="catalog">
        <p class="px-1 text-(--ink)">
          {{ t("imageGeneration.catalogCount", { count: catalog.models.length }) }}
        </p>
        <p v-if="catalog.warning" class="mt-2 px-1 text-xs leading-relaxed text-(--earned)">
          {{ catalog.warning }}
        </p>
        <ul v-if="catalog.models.length" class="stage-list mt-3">
          <li
            v-for="model in catalog.models"
            :key="model"
            class="px-4 py-2 font-mono text-xs break-all text-(--muted)"
          >
            {{ model }}
          </li>
        </ul>
      </template>
    </div>
    <p v-if="error" role="alert" class="mt-2 text-sm text-red-300">{{ error }}</p>
    <footer
      v-if="mode === 'edit'"
      class="mt-3 flex shrink-0 justify-end gap-2 border-t border-(--rule) pt-3"
    >
      <button type="button" class="stage-btn" :disabled="busy" @click="emit('close')">
        {{ t("common.cancel") }}
      </button>
      <button
        type="button"
        class="stage-btn-primary"
        :disabled="busy || !draft?.label.trim()"
        @click="save"
      >
        <LoaderCircle v-if="busy" :size="15" class="animate-spin" />
        <Save v-else :size="15" />
        {{ t("common.save") }}
      </button>
    </footer>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, toRaw } from "vue";
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import { LoaderCircle, Save } from "@lucide/vue";
import GlassRow from "@/components/ui/GlassRow.vue";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import {
  listImageModels,
  type ImageModelCatalog,
  type ImageGenerationSettings,
  type ImageProfile,
} from "@/api/services/image-generation";
import ImageGenerationConfig from "@/components/settings/image-generation/ImageGenerationConfig.vue";
import ProviderPanelHeader from "@/components/settings/llm-providers/ProviderPanelHeader.vue";
import { scrollAreaClass } from "@/components/settings/llm-providers/shared";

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

const title = computed(() =>
  props.mode === "test"
    ? t("imageGeneration.catalogTest", { name: props.item?.label ?? "" })
    : t(props.item ? "imageGeneration.editProvider" : "imageGeneration.addProvider"),
);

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
