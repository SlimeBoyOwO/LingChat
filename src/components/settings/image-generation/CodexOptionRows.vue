<template>
  <GlassRow :title="t('imageGeneration.codexOptions.resolution')">
    <template #help>
      <ToolHelpPopover :text="t('imageGeneration.codexOptions.resolutionHint')" />
    </template>
    <select
      v-model="resolution"
      class="stage-field w-full cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.resolution')"
    >
      <option v-if="overrides" value="">
        {{ t("imageGeneration.codexOptions.followConfig") }}
      </option>
      <option value="auto">{{ t("imageGeneration.codexOptions.auto") }}</option>
      <option v-for="size in sizes" :key="size" :value="size">
        {{ size.replace("x", " × ") }}
      </option>
      <option value="custom">{{ t("imageGeneration.codexOptions.custom") }}</option>
    </select>
  </GlassRow>
  <GlassRow
    v-if="resolution === 'custom'"
    :title="t('imageGeneration.codexOptions.customResolution')"
  >
    <input
      :value="customSize"
      type="text"
      class="stage-field w-full py-2"
      placeholder="1536×864"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.customResolution')"
      @input="update({ size: fieldValue($event) })"
    />
  </GlassRow>
  <GlassRow :title="t('imageGeneration.codexOptions.quality')">
    <template #help>
      <ToolHelpPopover :text="t('imageGeneration.codexOptions.qualityHint')" />
    </template>
    <select
      v-model="quality"
      class="stage-field w-full cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.quality')"
    >
      <option v-if="overrides" value="">
        {{ t("imageGeneration.codexOptions.followConfig") }}
      </option>
      <option v-if="!overrides && !qualities.includes(quality)" :value="quality">
        {{ quality }}
      </option>
      <option v-for="value in qualities" :key="value" :value="value">
        {{ t(`imageGeneration.codexOptions.${value}`) }}
      </option>
    </select>
  </GlassRow>
  <GlassRow :title="t('imageGeneration.codexOptions.background')">
    <template #help>
      <ToolHelpPopover :text="t('imageGeneration.codexOptions.backgroundHint')" />
    </template>
    <select
      v-model="background"
      class="stage-field w-full cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.background')"
    >
      <option v-if="overrides" value="">
        {{ t("imageGeneration.codexOptions.followConfig") }}
      </option>
      <option value="auto">{{ t("imageGeneration.codexOptions.auto") }}</option>
      <option value="opaque">{{ t("imageGeneration.codexOptions.opaque") }}</option>
      <option value="transparent" :disabled="!supportsTransparency">
        {{ t("imageGeneration.codexOptions.transparent") }}
      </option>
    </select>
  </GlassRow>
  <GlassRow :title="t('imageGeneration.codexOptions.outputFormat')">
    <template #help>
      <ToolHelpPopover :text="t('imageGeneration.codexOptions.outputFormatHint')" />
    </template>
    <select
      v-model="outputFormat"
      class="stage-field w-full cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.outputFormat')"
    >
      <option v-if="overrides" value="">
        {{ t("imageGeneration.codexOptions.followConfig") }}
      </option>
      <option v-else value="">{{ t("imageGeneration.codexOptions.formatPng") }}</option>
      <option value="jpeg" :disabled="effectiveBackground === 'transparent'">JPEG</option>
      <option value="webp">WebP</option>
    </select>
  </GlassRow>
  <div v-if="showCompression" class="px-4 py-3.5 md:px-5">
    <ToolParamSlider
      :label="t('imageGeneration.codexOptions.outputCompression')"
      :model-value="modelValue.output_compression"
      :fallback="100"
      :min="0"
      :max="100"
      :step="5"
      suffix="%"
      :hint="t('imageGeneration.codexOptions.outputCompressionHint')"
      :disabled="disabled"
      @update:model-value="update({ output_compression: $event })"
    />
  </div>
  <GlassRow :title="t('imageGeneration.codexOptions.moderation')">
    <template #help>
      <ToolHelpPopover :text="t('imageGeneration.codexOptions.moderationHint')" />
    </template>
    <select
      v-model="moderation"
      class="stage-field w-full cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.moderation')"
    >
      <option v-if="overrides" value="">
        {{ t("imageGeneration.codexOptions.followConfig") }}
      </option>
      <option v-else value="">{{ t("imageGeneration.codexOptions.auto") }}</option>
      <option value="low">{{ t("imageGeneration.codexOptions.low") }}</option>
    </select>
  </GlassRow>
  <GlassRow v-if="supportsFidelity" :title="t('imageGeneration.codexOptions.inputFidelity')">
    <template #help>
      <ToolHelpPopover :text="t('imageGeneration.codexOptions.inputFidelityHint')" />
    </template>
    <select
      v-model="inputFidelity"
      class="stage-field w-full cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.inputFidelity')"
    >
      <option v-if="overrides" value="">
        {{ t("imageGeneration.codexOptions.followConfig") }}
      </option>
      <option v-else value="">{{ t("imageGeneration.codexOptions.auto") }}</option>
      <option value="low">{{ t("imageGeneration.codexOptions.low") }}</option>
      <option value="high">{{ t("imageGeneration.codexOptions.high") }}</option>
    </select>
  </GlassRow>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import GlassRow from "@/components/ui/GlassRow.vue";
import ToolHelpPopover from "@/components/settings/tools/ToolHelpPopover.vue";
import ToolParamSlider from "@/components/settings/tools/fields/ToolParamSlider.vue";

/** 供应商设置与生图弹窗共用的取值形状；弹窗用 null 表示“跟随配置”。 */
export interface CodexOptionValues {
  size: string | null;
  quality: string | null;
  background: "auto" | "opaque" | "transparent" | null;
  output_format: string | null;
  output_compression: number | null;
  moderation: string | null;
  input_fidelity: string | null;
}
const modelValue = defineModel<CodexOptionValues>({ required: true });
const props = defineProps<{
  model: string;
  disabled?: boolean;
  overrides?: boolean;
  configBackground?: "auto" | "opaque" | "transparent";
  configFormat?: string;
}>();
const { t } = useI18n();
const qualities = ["auto", "low", "medium", "high"];
const standardSizes = ["1024x1024", "1024x1536", "1536x1024"];
const additionalSizes = ["864x1536", "1536x864", "1152x2048", "2048x1152", "2048x2048"];
const sizes = computed(() =>
  /^(?:gpt-image-1(?:[.-]|$)|chatgpt-image-latest$)/.test(props.model)
    ? standardSizes
    : [...standardSizes, ...additionalSizes],
);
const supportsTransparency = computed(() => !/^gpt-image-2(?:-|$)/.test(props.model));
// gpt-image-2 及以上自动高保真处理输入图，不再提供 input_fidelity 选项。
const supportsFidelity = computed(
  () =>
    !props.model.startsWith("gpt-image-2-") &&
    !props.model.startsWith("gpt-image-2.") &&
    props.model !== "gpt-image-2",
);
const editingCustomSize = ref(false);
const fieldValue = (event: Event) => (event.target as HTMLInputElement).value;

function update(fields: Partial<CodexOptionValues>) {
  modelValue.value = { ...modelValue.value, ...fields };
}

const resolution = computed({
  get() {
    const size = modelValue.value.size;
    if (props.overrides && size == null) return "";
    const value = size || "auto";
    return editingCustomSize.value || (value !== "auto" && !sizes.value.includes(value))
      ? "custom"
      : value;
  },
  set(size: string) {
    editingCustomSize.value = size === "custom";
    if (editingCustomSize.value) return;
    update({ size: props.overrides && size === "" ? null : size === "auto" ? "" : size });
  },
});
const customSize = computed(() => {
  const size = modelValue.value.size;
  return !size || size === "auto" ? "" : size;
});
const quality = computed({
  get: () => modelValue.value.quality ?? (props.overrides ? "" : "auto"),
  set: (value: string) =>
    update({ quality: props.overrides && value === "" ? null : value === "auto" ? "" : value }),
});
const effectiveBackground = computed(
  () => modelValue.value.background ?? props.configBackground ?? "auto",
);
const effectiveFormat = computed(() => modelValue.value.output_format ?? props.configFormat ?? "");
const background = computed<string>({
  get: () => modelValue.value.background ?? (props.overrides ? "" : "auto"),
  set: (value) => {
    // 透明背景仅支持 PNG/WebP；切到透明时把 JPEG 重置为默认 PNG。
    const patch: Partial<CodexOptionValues> = {
      background:
        props.overrides && value === "" ? null : (value as "auto" | "opaque" | "transparent"),
    };
    if (value === "transparent" && effectiveFormat.value === "jpeg") {
      patch.output_format = props.overrides ? null : "";
      patch.output_compression = null;
    }
    update(patch);
  },
});
const outputFormat = computed({
  get: () => modelValue.value.output_format ?? (props.overrides ? "" : ""),
  set: (value: string) => {
    if (props.overrides && value === "") {
      update({ output_format: null, output_compression: null });
      return;
    }
    update({
      output_format: value,
      output_compression: value ? (modelValue.value.output_compression ?? 100) : null,
    });
  },
});
const showCompression = computed(() =>
  props.overrides
    ? modelValue.value.output_format != null && modelValue.value.output_format !== ""
    : !!modelValue.value.output_format,
);
const moderation = computed({
  get: () => modelValue.value.moderation ?? "",
  set: (value: string) => update({ moderation: props.overrides && value === "" ? null : value }),
});
const inputFidelity = computed({
  get: () => modelValue.value.input_fidelity ?? "",
  set: (value: string) =>
    update({ input_fidelity: props.overrides && value === "" ? null : value }),
});
</script>
