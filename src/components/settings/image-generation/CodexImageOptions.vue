<template>
  <GlassRow :title="t('imageGeneration.codexOptions.resolution')">
    <select
      v-model="resolution"
      class="stage-field w-44 cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.resolution')"
    >
      <option value="auto">{{ t("imageGeneration.codexOptions.auto") }}</option>
      <option v-for="size in sizes" :key="size" :value="size">{{ size.replace("x", " × ") }}</option>
      <option value="custom">{{ t("imageGeneration.codexOptions.custom") }}</option>
    </select>
  </GlassRow>
  <GlassRow v-if="resolution === 'custom'" :title="t('imageGeneration.codexOptions.customResolution')">
    <input
      :value="modelValue.size === 'auto' ? '' : modelValue.size"
      type="text"
      class="stage-field w-44 py-2"
      placeholder="1536×864"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.customResolution')"
      @input="update({ size: fieldValue($event) })"
    />
  </GlassRow>
  <GlassRow :title="t('imageGeneration.codexOptions.quality')">
    <select
      v-model="quality"
      class="stage-field w-44 cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.quality')"
    >
      <option v-if="!qualities.includes(quality)" :value="quality">{{ quality }}</option>
      <option v-for="value in qualities" :key="value" :value="value">
        {{ t(`imageGeneration.codexOptions.${value}`) }}
      </option>
    </select>
  </GlassRow>
  <GlassRow :title="t('imageGeneration.codexOptions.background')">
    <select
      v-model="background"
      class="stage-field w-44 cursor-pointer py-2"
      :disabled="disabled"
      :aria-label="t('imageGeneration.codexOptions.background')"
    >
      <option value="auto">{{ t("imageGeneration.codexOptions.auto") }}</option>
      <option value="opaque">{{ t("imageGeneration.codexOptions.opaque") }}</option>
      <option value="transparent" :disabled="!supportsTransparency">
        {{ t("imageGeneration.codexOptions.transparent") }}
      </option>
    </select>
  </GlassRow>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ImageGenerationSettings } from "@/api/services/image-generation";
import GlassRow from "@/components/ui/GlassRow.vue";

const modelValue = defineModel<ImageGenerationSettings>({ required: true });
const props = defineProps<{ model: string; disabled?: boolean }>();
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
const editingCustomSize = ref(false);
const fieldValue = (event: Event) => (event.target as HTMLInputElement).value;

function update(fields: Partial<ImageGenerationSettings>) {
  modelValue.value = { ...modelValue.value, ...fields };
}

const resolution = computed({
  get() {
    const size = modelValue.value.size || "auto";
    return editingCustomSize.value || (size !== "auto" && !sizes.value.includes(size))
      ? "custom"
      : size;
  },
  set(size: string) {
    editingCustomSize.value = size === "custom";
    if (!editingCustomSize.value) update({ size: size === "auto" ? "" : size });
  },
});
const quality = computed({
  get: () => modelValue.value.quality || "auto",
  set: (value: string) => update({ quality: value === "auto" ? "" : value }),
});
const background = computed<ImageGenerationSettings["codex_background"]>({
  get: () => modelValue.value.codex_background,
  set: (codex_background) => update({ codex_background }),
});
</script>
