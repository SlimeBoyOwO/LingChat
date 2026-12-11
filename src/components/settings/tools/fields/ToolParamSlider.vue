<template>
  <div class="block">
    <div class="flex items-center justify-between gap-2">
      <span class="text-sm font-medium text-(--ink)">{{ label }}</span>
      <span class="flex items-center gap-2">
        <span class="text-xs text-(--muted) tabular-nums">{{
          modelValue == null ? t("imageGeneration.followDefault") : modelValue
        }}</span>
        <button
          v-if="modelValue != null"
          type="button"
          class="cursor-pointer text-xs text-(--muted) underline hover:text-(--ink) disabled:cursor-not-allowed"
          :disabled="disabled"
          @click="emit('update:modelValue', null)"
        >
          {{ t("imageGeneration.resetDefault") }}
        </button>
      </span>
    </div>
    <input
      type="range"
      class="mt-2 w-full cursor-pointer accent-(--earned) disabled:cursor-not-allowed disabled:opacity-50"
      :min="min"
      :max="max"
      :step="step"
      :value="modelValue ?? fallback"
      :disabled="disabled"
      @input="emit('update:modelValue', Number(($event.target as HTMLInputElement).value))"
    />
    <p v-if="hint" class="mt-1 text-xs leading-relaxed text-(--muted)">{{ hint }}</p>
  </div>
</template>
<script setup lang="ts">
import { useI18n } from "vue-i18n";
defineProps<{
  label: string;
  modelValue: number | null;
  fallback: number;
  min: number;
  max: number;
  step: number;
  hint?: string;
  disabled?: boolean;
}>();
const emit = defineEmits<{ "update:modelValue": [value: number | null] }>();
const { t } = useI18n();
</script>
