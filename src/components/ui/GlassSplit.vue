<template>
  <div
    class="grid h-full min-h-0 w-full"
    :class="
      pane
        ? 'grid-cols-1'
        : 'grid-cols-[220px_minmax(0,1fr)] gap-x-2 lg:grid-cols-[248px_minmax(0,1fr)]'
    "
  >
    <aside
      v-show="pane !== 'main'"
      class="flex min-h-0 min-w-0 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] flex-col overflow-y-auto px-3 py-4"
      :class="{ 'border-e border-(--rule) md:px-5 md:py-6': !pane }"
    >
      <slot name="index" />
    </aside>
    <section v-show="pane !== 'index'" class="flex min-h-0 min-w-0 flex-col" :aria-label="title">
      <header
        v-if="title"
        class="relative mx-3 flex shrink-0 items-center gap-3 border-b border-(--rule) pt-3 pb-3 after:absolute after:-bottom-px after:left-0 after:w-[42px] after:border-b-2 after:border-(--stage-accent) md:mx-7 md:pt-6"
      >
        <slot name="lead" />
        <div class="min-w-0 flex-1">
          <h2 class="font-journal truncate text-lg font-bold md:text-2xl">{{ title }}</h2>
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
import { useTemplateRef } from "vue";

/**
 * 全屏透明界面的目录 + 正文分栏；pane 指定时只显示其中一栏，供窄屏逐级浏览。
 * body 为正文滚动容器；fill 时正文不滚动，交由内容自行分栏滚动。
 */
defineProps<{ pane?: "index" | "main"; title?: string; subtitle?: string; fill?: boolean }>();
const body = useTemplateRef<HTMLDivElement>("body");
defineExpose({ body });
</script>
