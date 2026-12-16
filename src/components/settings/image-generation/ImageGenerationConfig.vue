<template>
  <div class="space-y-6 text-sm">
    <div class="stage-list">
      <slot />
      <GlassRow :title="t('settings.llmProviders.form.providerType')">
        <select
          :value="modelValue.provider"
          class="stage-field w-56 cursor-pointer py-2"
          :disabled="disabled"
          :aria-label="t('settings.llmProviders.form.providerType')"
          @change="changeProvider(fieldValue($event))"
        >
          <option v-if="!selectedProvider" :value="modelValue.provider" disabled>
            {{ t("imageGeneration.providerUnavailable") }}
          </option>
          <option v-for="provider in providers" :key="provider.id" :value="provider.id">
            {{ provider.label }}
          </option>
        </select>
      </GlassRow>
      <template v-if="selectedProvider?.custom">
        <GlassRow :title="t('imageGeneration.baseUrl')" stack>
          <input
            :value="modelValue.base_url"
            type="text"
            class="stage-field"
            :disabled="disabled"
            @input="update('base_url', fieldValue($event))"
          />
        </GlassRow>
        <GlassRow :title="t('imageGeneration.apiKey')" stack>
          <input
            :value="modelValue.api_key"
            type="password"
            autocomplete="off"
            class="stage-field"
            :disabled="disabled"
            @input="update('api_key', fieldValue($event))"
          />
        </GlassRow>
      </template>
      <NovelAiConfig
        v-if="isNovelAi && modelValue.novelai"
        :model-value="modelValue.novelai"
        :disabled="disabled"
        @update:model-value="update('novelai', $event)"
      />
      <GlassRow :title="t('imageGeneration.model')" :desc="t('imageGeneration.modelHint')" stack>
        <div class="flex flex-wrap gap-2">
          <input
            v-if="manualModel"
            :value="modelValue.model"
            type="text"
            :placeholder="t('imageGeneration.manualModel')"
            :aria-label="t('imageGeneration.model')"
            autocomplete="off"
            class="stage-field min-w-48 flex-1"
            :disabled="disabled"
            @input="update('model', fieldValue($event))"
          />
          <select
            v-else
            :value="modelValue.model"
            :aria-label="t('imageGeneration.model')"
            class="stage-field min-w-48 flex-1 cursor-pointer"
            :disabled="disabled"
            @change="update('model', fieldValue($event))"
          >
            <option value="" :disabled="catalog?.allow_automatic === false">
              {{
                catalog?.allow_automatic === false
                  ? t("imageGeneration.manualModel")
                  : t("imageGeneration.autoModel")
              }}
            </option>
            <option
              v-if="modelValue.model && !catalog?.models.includes(modelValue.model)"
              :value="modelValue.model"
            >
              {{ modelValue.model }}
            </option>
            <option v-for="model in catalog?.models ?? []" :key="model" :value="model">
              {{ model }}
            </option>
          </select>
          <button
            type="button"
            class="stage-btn"
            :disabled="loading || disabled || !selectedProvider"
            @click="refreshModels(true)"
          >
            <RefreshCw :size="15" :class="{ 'animate-spin': loading }" />
            {{ loading ? t("imageGeneration.loading") : t("imageGeneration.refreshModels") }}
          </button>
          <button
            v-if="selectedProvider"
            type="button"
            class="stage-btn"
            :disabled="disabled"
            @click="manualModel = !manualModel"
          >
            {{ manualModel ? t("imageGeneration.chooseModel") : t("imageGeneration.enterModel") }}
          </button>
        </div>
      </GlassRow>
    </div>
    <p v-if="catalog?.warning" class="px-1 text-xs leading-relaxed text-(--earned)">
      {{ catalog.warning }}
    </p>
    <p v-if="error" role="alert" class="px-1 text-sm text-red-300">{{ error }}</p>
    <details>
      <summary class="stage-caption cursor-pointer select-none hover:text-(--ink)">
        {{ t("imageGeneration.advanced") }}
      </summary>
      <div class="stage-list">
        <CodexImageOptions
          v-if="selectedProvider?.protocol === 'codex'"
          :model-value="modelValue"
          :model="modelValue.model || catalog?.models[0] || ''"
          :disabled="disabled"
          @update:model-value="emit('update:modelValue', $event)"
        />
        <template v-else-if="!isNovelAi">
          <GlassRow :title="t('imageGeneration.size')">
            <input
              :value="modelValue.size"
              type="text"
              class="stage-field w-44 py-2"
              :disabled="disabled"
              @input="update('size', fieldValue($event))"
            />
          </GlassRow>
          <GlassRow :title="t('imageGeneration.quality')">
            <input
              :value="modelValue.quality"
              type="text"
              class="stage-field w-44 py-2"
              :disabled="disabled"
              @input="update('quality', fieldValue($event))"
            />
          </GlassRow>
        </template>
        <GlassRow :title="t('imageGeneration.timeout')">
          <input
            :value="modelValue.timeout_secs"
            type="number"
            min="30"
            max="900"
            class="stage-field w-32 py-2"
            :disabled="disabled"
            @input="update('timeout_secs', Number(fieldValue($event)))"
          />
        </GlassRow>
        <GlassRow :title="t('imageGeneration.catalogUrl')" stack>
          <input
            :value="isNovelAi ? (modelValue.novelai?.models_url ?? '') : modelValue.models_url"
            type="text"
            class="stage-field"
            :disabled="disabled"
            @input="updateCatalogUrl(fieldValue($event))"
          />
        </GlassRow>
        <NovelAiConfig
          v-if="isNovelAi && modelValue.novelai"
          :model-value="modelValue.novelai"
          :disabled="disabled"
          advanced
          @update:model-value="update('novelai', $event)"
        />
      </div>
      <p class="mt-2 px-1 text-xs leading-relaxed text-(--muted)">
        {{ t("imageGeneration.advancedHint") }}
      </p>
    </details>
  </div>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RefreshCw } from "@lucide/vue";
import GlassRow from "@/components/ui/GlassRow.vue";
import CodexImageOptions from "./CodexImageOptions.vue";
import NovelAiConfig from "./NovelAiConfig.vue";
import {
  listImageModels,
  type ImageGenerationSettings,
  type ImageModelCatalog,
  type ImageProviderInfo,
} from "@/api/services/image-generation";

/** 生图供应商的连接与模型设置；默认插槽放在设置列表最前，供外层插入名称等字段 */
const props = defineProps<{
  modelValue: ImageGenerationSettings;
  disabled?: boolean;
  defaults: ImageGenerationSettings;
  providers: ImageProviderInfo[];
}>();
const emit = defineEmits<{ "update:modelValue": [value: ImageGenerationSettings] }>();
const { t } = useI18n();
const providers = computed(() => props.providers);
const catalog = ref<ImageModelCatalog | null>(null);
const error = ref("");
const loading = ref(false);
const manualModel = ref(false);
const selectedProvider = computed(() =>
  providers.value.find((p) => p.id === props.modelValue.provider),
);
const isNovelAi = computed(() => selectedProvider.value?.protocol === "novelai");
let revision = 0;
const fieldValue = (event: Event) => (event.target as HTMLInputElement | HTMLSelectElement).value;
function update<K extends keyof ImageGenerationSettings>(
  key: K,
  value: ImageGenerationSettings[K],
) {
  emit("update:modelValue", { ...props.modelValue, [key]: value });
}
function changeProvider(provider: string) {
  manualModel.value = false;
  emit("update:modelValue", {
    ...props.defaults,
    provider,
    novelai: { ...props.defaults.novelai },
  });
}
function updateCatalogUrl(value: string) {
  if (isNovelAi.value && props.modelValue.novelai)
    update("novelai", { ...props.modelValue.novelai, models_url: value });
  else update("models_url", value);
}
async function refreshModels(force: boolean) {
  if (!selectedProvider.value) {
    error.value = t("imageGeneration.providerUnavailable");
    return;
  }
  const request = ++revision;
  loading.value = true;
  error.value = "";
  try {
    const result = await listImageModels({ ...props.modelValue }, force);
    if (request !== revision) return;
    catalog.value = result;
    if (
      (!result.models.length && !result.allow_automatic) ||
      (props.modelValue.model && !result.models.includes(props.modelValue.model))
    )
      manualModel.value = true;
  } catch (cause) {
    if (request === revision) {
      error.value = String(cause);
      manualModel.value = true;
    }
  } finally {
    if (request === revision) loading.value = false;
  }
}
watch(
  () => [
    props.modelValue.provider,
    props.modelValue.base_url,
    props.modelValue.api_key,
    props.modelValue.models_url,
    props.modelValue.novelai?.api_key,
    props.modelValue.novelai?.base_url,
    props.modelValue.novelai?.models_url,
    props.modelValue.novelai?.frontend_url,
  ],
  (_, previous) => {
    revision++;
    catalog.value = null;
    error.value = "";
    loading.value = false;
    if (providers.value.length && !selectedProvider.value) {
      error.value = t("imageGeneration.providerUnavailable");
      manualModel.value = true;
      return;
    }
    if (
      !previous &&
      selectedProvider.value &&
      (!selectedProvider.value.custom || props.modelValue.base_url.trim())
    ) {
      void refreshModels(false);
    }
  },
  { immediate: true },
);
watch(
  () => props.modelValue.provider,
  () => {
    manualModel.value = false;
  },
);
onBeforeUnmount(() => {
  revision++;
});
</script>
