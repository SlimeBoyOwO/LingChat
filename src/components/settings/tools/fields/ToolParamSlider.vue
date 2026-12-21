<template>
  <div class="block">
    <div class="flex items-center justify-between gap-2">
      <span class="flex min-w-0 items-center gap-1.5 text-sm font-medium text-(--ink)">
        <span>{{ label }}</span>
        <ToolHelpPopover v-if="hint" :text="hint" />
      </span>
      <span class="flex shrink-0 items-center gap-2 whitespace-nowrap">
        <span class="text-xs text-(--muted) tabular-nums">{{
          modelValue == null ? t("imageGeneration.followDefault") : displayValue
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
    <Slider
      class="mt-1"
      :model-value="modelValue ?? fallback"
      :min="min"
      :max="max"
      :step="step"
      :disabled="disabled"
      @update:model-value="emit('update:modelValue', Number($event))"
    />
  </div>
</template>
<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { Slider } from "@/components/base";
import ToolHelpPopover from "@/components/settings/tools/ToolHelpPopover.vue";
const props = defineProps<{
  label: string;
  modelValue: number | null;
  fallback: number;
  min: number;
  max: number;
  step: number;
  hint?: string;
  disabled?: boolean;
  suffix?: string;
}>();
const emit = defineEmits<{ "update:modelValue": [value: number | null] }>();
const { t } = useI18n();
const displayValue = computed(() => `${props.modelValue}${props.suffix ?? ""}`);
</script>
