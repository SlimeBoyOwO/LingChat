<template>
  <div
    class="flex h-full min-h-0 w-full transition-[column-gap] duration-300 ease-[cubic-bezier(0.18,0.89,0.32,1)]"
    :class="[side === 'right' ? 'flex-row-reverse' : 'flex-row', collapsed ? 'gap-x-0' : 'gap-x-2']"
  >
    <div
      v-show="pane !== 'main'"
      class="shrink-0 overflow-hidden transition-[width,opacity] duration-300 ease-[cubic-bezier(0.18,0.89,0.32,1)]"
      :class="pane ? 'w-full' : collapsed ? 'w-0 opacity-0' : 'w-[220px] opacity-100 lg:w-[248px]'"
      :inert="collapsed || undefined"
    >
      <aside
        class="flex h-full min-h-0 min-w-0 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] flex-col overflow-y-auto px-3 py-4 transition-transform duration-300 ease-[cubic-bezier(0.18,0.89,0.32,1)]"
        :class="[
          pane ? 'w-full' : 'w-[220px] lg:w-[248px]',
          {
            'border-s border-(--rule)': !pane && side === 'right',
            'border-e border-(--rule)': !pane && side === 'left',
            'md:px-5 md:py-6': !pane,
          },
          collapsed ? (side === 'right' ? 'translate-x-10' : '-translate-x-10') : 'translate-x-0',
        ]"
      >
        <slot name="index" />
      </aside>
    </div>
    <section
      v-show="pane !== 'index'"
      class="flex min-h-0 min-w-0 flex-1 flex-col"
      :aria-label="title"
    >
      <header
        v-if="title"
        class="relative mx-3 flex shrink-0 items-center gap-3 border-b border-(--rule) pt-3 pb-3 after:absolute after:-bottom-px after:left-0 after:w-[42px] after:border-b-2 after:border-(--stage-accent) md:mx-7 md:pt-6"
      >
        <slot name="lead" />
        <div class="min-w-0 flex-1">
          <h2 class="truncate text-lg font-bold md:text-2xl">{{ title }}</h2>
          <p v-if="subtitle" class="mt-1 truncate text-xs text-(--muted) md:text-sm">
            {{ subtitle }}
          </p>
        </div>
        <slot name="actions" />
      </header>
      <div
        ref="body"
        class="min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] px-3 py-4 md:px-7 md:py-5"
        :class="fill ? 'flex flex-col overflow-hidden' : 'overflow-y-auto overscroll-contain'"
      >
        <slot />
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, useTemplateRef } from "vue";

/**
 * 全屏透明界面的目录 + 正文分栏；pane 指定时只显示其中一栏，供窄屏逐级浏览。
 * body 为正文滚动容器；fill 时正文不滚动，交由内容自行分栏滚动。
 * side 指定目录在左还是右；collapsibleIndex + indexCollapsed 提供桌面端目录的展开收起动画。
 */
const props = withDefaults(
  defineProps<{
    pane?: "index" | "main";
    title?: string;
    subtitle?: string;
    fill?: boolean;
    side?: "left" | "right";
    collapsibleIndex?: boolean;
    indexCollapsed?: boolean;
  }>(),
  { side: "left", collapsibleIndex: false, indexCollapsed: false },
);
const body = useTemplateRef<HTMLDivElement>("body");
defineExpose({ body });

/** 仅在桌面双栏模式下折叠，窄屏由 pane 控制单栏切换 */
const collapsed = computed(() => props.collapsibleIndex && !props.pane && props.indexCollapsed);
</script>
