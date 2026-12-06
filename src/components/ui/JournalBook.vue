<template>
  <section
    class="journal-paper grid h-full min-h-0 w-full grid-rows-[auto_minmax(0,1fr)] overflow-hidden text-(--ink) md:grid-cols-[232px_minmax(0,1fr)] md:grid-rows-[minmax(0,1fr)] lg:grid-cols-[248px_minmax(0,1fr)] max-md:landscape:grid-cols-[minmax(132px,26%)_minmax(0,1fr)] max-md:landscape:grid-rows-[minmax(0,1fr)]"
    :style="accentStyle"
    :class="
      glass
        ? 'gap-x-2'
        : 'journal-stack rounded-[5px_10px_10px_5px] border border-(--edge) bg-(--paper)'
    "
    :data-mode="glass ? 'glass' : appearance.affectionDarkMode ? 'dark' : 'light'"
    :aria-label="title"
  >
    <aside
      class="index-paper journal-grid min-h-0 min-w-0 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] border-b border-(--rule) px-4 py-3 md:overflow-y-auto md:border-e md:border-b-0 md:px-5 md:py-7 max-md:landscape:overflow-y-auto max-md:landscape:border-e max-md:landscape:border-b-0"
    >
      <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 md:block">
        <h2 class="font-journal flex items-center gap-2 text-lg font-bold tracking-wide md:text-xl">
          <component
            :is="icon"
            :size="20"
            :stroke-width="1.6"
            class="shrink-0 text-(--accent-color)"
          />
          {{ title }}
        </h2>
        <div
          v-if="total"
          :class="
            glass
              ? 'md:mt-6 md:mb-5 md:rounded-xl md:border md:border-(--rule) md:bg-(--slip) md:px-4 md:pt-3.5 md:pb-3'
              : 'collection-slip md:relative md:mx-[0.2rem] md:mt-[1.7rem] md:mb-[1.4rem] md:-rotate-2 md:bg-(--slip) md:px-[16px] md:pt-[14px] md:pb-[12px]'
          "
        >
          <div class="flex items-center justify-between gap-3">
            <div class="flex items-baseline gap-1.5 md:block">
              <p class="text-xs font-medium text-(--muted)">{{ progressLabel }}</p>
              <p class="font-journal flex items-baseline gap-1.5 leading-none tabular-nums">
                <strong class="text-2xl font-medium text-(--earned) md:text-[40px]">{{
                  completed
                }}</strong>
                <span class="text-sm text-(--muted)">/ {{ total }}</span>
              </p>
            </div>
            <span
              aria-hidden="true"
              class="hidden size-11 -rotate-12 place-items-center rounded-full border border-dashed border-current text-(--earned) outline outline-offset-2 outline-current md:grid"
            >
              <component :is="stamp" :size="23" :stroke-width="1.5" />
            </span>
          </div>
          <div
            aria-hidden="true"
            class="mt-2.5 hidden h-[3px] overflow-hidden rounded-full bg-(--rule) md:block"
          >
            <div
              class="h-full bg-(--earned)"
              :style="{ width: (100 * completed) / total + '%' }"
            ></div>
          </div>
        </div>
      </div>
      <slot name="index" />
    </aside>
    <section class="entries-paper flex min-h-0 min-w-0 flex-col" :aria-label="pageLabel">
      <slot />
    </section>
  </section>
</template>

<script setup lang="ts">
import { computed, type Component } from "vue";
import { useAppearanceStore } from "@/stores/modules/appearance";
import { useSettingsStore } from "@/stores/modules/settings";
import { resolveAccent } from "@/composables/app/useAccentColor";

defineProps<{
  title: string;
  icon: Component;
  stamp: Component;
  progressLabel: string;
  completed: number;
  total: number;
  pageLabel?: string;
  glass?: boolean;
}>();
const appearance = useAppearanceStore();
const settings = useSettingsStore();

// 手记整体跟随全局主题色；玻璃样式本身把强调色和 --rose 固定成了玫瑰色，这里在面板内还原
const accentStyle = computed(() => {
  const accent = resolveAccent(settings.display.accentColor || undefined);
  return {
    "--rose": accent.color,
    "--accent-color": accent.color,
    "--accent-color-end": accent.end,
    "--accent-on": accent.on,
    "--stage-accent": accent.color,
    "--stage-on-accent": accent.on,
  };
});
</script>

<style scoped>
.journal-paper :deep(:focus-visible) {
  outline: 2px solid var(--binding);
  outline-offset: 2px;
}
.entries-paper {
  background: linear-gradient(to right, var(--gutter), transparent 14px), var(--paper);
}
@media (min-width: 48rem) {
  .collection-slip {
    box-shadow:
      0 1px 2px #30352a32,
      1px 3px 7px #30352a18;
  }
  .collection-slip::before {
    content: "";
    position: absolute;
    top: -7px;
    left: calc(50% - 28px);
    width: 56px;
    height: 14px;
    transform: rotate(4deg);
    background: repeating-linear-gradient(96deg, #ffffff30 0 2px, transparent 2px 4px), var(--tape);
  }
}
</style>
