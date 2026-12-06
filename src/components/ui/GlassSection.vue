<template>
  <section>
    <div v-if="title || $slots.actions" class="mb-2 flex items-end gap-3 px-1">
      <div class="min-w-0 flex-1">
        <h3 class="text-xs font-semibold tracking-widest text-(--muted)">{{ title }}</h3>
        <p v-if="desc" class="mt-1 text-xs leading-relaxed text-(--muted)/80">{{ desc }}</p>
      </div>
      <slot name="actions" />
    </div>
    <div :class="{ 'stage-list': !bare }">
      <slot />
    </div>
  </section>
</template>

<script setup lang="ts">
/** 全屏透明界面里的一组设置：小标题 + 分隔列表；bare 时不套列表外框，供卡片网格等自排版内容使用。 */
defineProps<{ title?: string; desc?: string; bare?: boolean }>();
</script>
