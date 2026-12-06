<template>
  <header class="mb-4 flex shrink-0 items-center gap-2">
    <button
      v-if="uiStore.isNarrowScreen"
      type="button"
      class="stage-icon-btn -ms-1"
      :aria-label="$t('settings.llmProviders.panel.backToList')"
      :disabled="disabled"
      @click="emit('close')"
    >
      <ChevronLeft :size="20" />
    </button>
    <h3 class="min-w-0 flex-1 truncate text-base font-semibold text-(--ink)">{{ title }}</h3>
    <button
      v-if="!uiStore.isNarrowScreen"
      type="button"
      class="stage-icon-btn"
      :aria-label="$t('common.close')"
      :disabled="disabled"
      @click="emit('close')"
    >
      <X :size="18" />
    </button>
  </header>
</template>

<script setup lang="ts">
import { ChevronLeft, X } from "@lucide/vue";
import { useUIStore } from "@/stores/modules/ui/ui";

/** 模型管理右侧面板的标题栏：窄屏显示返回列表，宽屏显示关闭 */
defineProps<{ title: string; disabled?: boolean }>();
const emit = defineEmits<{ close: [] }>();
const uiStore = useUIStore();
</script>
