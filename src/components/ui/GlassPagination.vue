<template>
  <nav v-if="totalPages > 1" class="flex items-center justify-center gap-1">
    <button
      type="button"
      class="stage-icon-btn disabled:pointer-events-none disabled:opacity-30"
      :disabled="modelValue <= 1"
      :title="$t('settings.shared.firstPage')"
      :aria-label="$t('settings.shared.firstPage')"
      @click="$emit('update:modelValue', 1)"
    >
      <ChevronsLeft :size="16" />
    </button>
    <button
      type="button"
      class="stage-icon-btn disabled:pointer-events-none disabled:opacity-30"
      :disabled="modelValue <= 1"
      :title="$t('settings.shared.prevPage')"
      :aria-label="$t('settings.shared.prevPage')"
      @click="$emit('update:modelValue', modelValue - 1)"
    >
      <ChevronLeft :size="16" />
    </button>
    <span class="px-3 text-xs text-(--muted) tabular-nums">
      {{ $t("settings.shared.pageOf", { current: modelValue, total: totalPages }) }}
    </span>
    <button
      type="button"
      class="stage-icon-btn disabled:pointer-events-none disabled:opacity-30"
      :disabled="modelValue >= totalPages"
      :title="$t('settings.shared.nextPage')"
      :aria-label="$t('settings.shared.nextPage')"
      @click="$emit('update:modelValue', modelValue + 1)"
    >
      <ChevronRight :size="16" />
    </button>
    <button
      type="button"
      class="stage-icon-btn disabled:pointer-events-none disabled:opacity-30"
      :disabled="modelValue >= totalPages"
      :title="$t('settings.shared.lastPage')"
      :aria-label="$t('settings.shared.lastPage')"
      @click="$emit('update:modelValue', totalPages)"
    >
      <ChevronsRight :size="16" />
    </button>
  </nav>
</template>

<script setup lang="ts">
import { ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight } from "@lucide/vue";

defineProps<{
  /** 当前页码，从 1 开始 */
  modelValue: number;
  totalPages: number;
}>();

defineEmits<{
  (e: "update:modelValue", value: number): void;
}>();
</script>
