<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-center gap-2">
      <button
        type="button"
        class="stage-icon-btn -ms-1"
        :aria-label="$t('ui.toolCalls.back')"
        @click="$emit('back')"
      >
        <ChevronLeft :size="20" />
      </button>
      <h3 class="min-w-0 flex-1 truncate text-base font-semibold">{{ title }}</h3>
      <div class="ms-auto flex items-center gap-2">
        <button v-if="showReset" type="button" class="stage-btn" @click="$emit('reset')">
          <RotateCcw :size="14" />
          {{ $t("ui.toolCalls.resetPackage") }}
        </button>
        <button type="button" class="stage-btn-primary" @click="$emit('save')">
          <Save :size="15" />
          {{ $t("ui.toolCalls.save") }}
        </button>
      </div>
    </div>

    <slot />
  </div>
</template>

<script setup lang="ts">
import { ChevronLeft, RotateCcw, Save } from "@lucide/vue";

defineProps<{
  title: string;
  showReset?: boolean;
}>();

defineEmits<{
  back: [];
  save: [];
  reset: [];
}>();
</script>
