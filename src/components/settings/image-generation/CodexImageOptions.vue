<template>
  <CodexOptionRows
    :model-value="rows"
    :model="model"
    :disabled="disabled"
    @update:model-value="onRows"
  />
</template>

<script setup lang="ts">
import { computed } from "vue";
import type { ImageGenerationSettings } from "@/api/services/image-generation";
import CodexOptionRows, { type CodexOptionValues } from "./CodexOptionRows.vue";

const modelValue = defineModel<ImageGenerationSettings>({ required: true });
defineProps<{ model: string; disabled?: boolean }>();

const rows = computed<CodexOptionValues>(() => ({
  size: modelValue.value.size,
  quality: modelValue.value.quality,
  background: modelValue.value.codex_background,
  output_format: modelValue.value.codex_output_format,
  output_compression: modelValue.value.codex_output_compression,
  moderation: modelValue.value.codex_moderation,
  input_fidelity: modelValue.value.codex_input_fidelity,
}));

function onRows(value: CodexOptionValues) {
  modelValue.value = {
    ...modelValue.value,
    size: value.size ?? "",
    quality: value.quality ?? "",
    codex_background: value.background ?? "auto",
    codex_output_format: value.output_format ?? "",
    codex_output_compression: value.output_compression,
    codex_moderation: value.moderation ?? "",
    codex_input_fidelity: value.input_fidelity ?? "",
  };
}
</script>
