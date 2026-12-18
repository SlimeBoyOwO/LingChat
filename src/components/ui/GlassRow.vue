<template>
  <div
    class="flex gap-x-6 gap-y-3 px-4 py-3.5 md:px-5"
    :class="stack ? 'flex-col' : 'flex-wrap items-center'"
  >
    <div class="min-w-0" :class="{ 'flex-1 basis-60': !stack }">
      <p class="flex items-center gap-1.5 text-sm font-medium text-(--ink)">
        <span>{{ title }}</span>
        <slot name="help" />
      </p>
      <p v-if="desc" class="mt-1 text-xs leading-relaxed text-(--muted)">{{ desc }}</p>
    </div>
    <div class="min-w-0" :class="stack ? 'w-full' : 'shrink-0'">
      <slot />
    </div>
  </div>
</template>

<script setup lang="ts">
/** 全屏透明界面里的一行设置：左侧标题与说明，右侧控件；stack 时控件另起一行铺满。 */
defineProps<{ title: string; desc?: string; stack?: boolean }>();
</script>
