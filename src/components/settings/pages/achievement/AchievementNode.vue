<template>
  <button
    type="button"
    class="achievement-node group flex w-[96px] cursor-pointer flex-col items-center gap-1 rounded-sm"
    :data-kind="kind"
    :data-unlocked="!!achievement.unlocked"
    :title="title"
    aria-haspopup="dialog"
    @click="emit('select', achievement)"
  >
    <span
      aria-hidden="true"
      class="relative grid size-[54px] shrink-0 place-items-center text-(--seal-ink) transition-transform group-hover:-translate-y-0.5 motion-reduce:transition-none"
      :class="{ '-translate-y-0.5': selected }"
    >
      <svg
        v-if="kind === 'challenge'"
        viewBox="0 0 100 100"
        class="challenge-seal absolute inset-0 size-full overflow-visible"
        aria-hidden="true"
      >
        <polygon
          :points="starOuter"
          fill="var(--seal-paper)"
          stroke="var(--seal-line)"
          stroke-width="2.8"
        />
        <polygon
          :points="starInner"
          fill="none"
          stroke="var(--seal-line)"
          stroke-width="1.8"
          :stroke-dasharray="achievement.unlocked ? undefined : '4 4'"
        />
      </svg>
      <span
        v-else
        class="seal absolute inset-0 rounded-full border-[1.5px] border-(--seal-line) bg-(--seal-paper) group-data-[kind=achievement]:rounded-[12px] before:absolute before:inset-[3px] before:rounded-[inherit] before:border before:border-(--seal-line)"
        :class="achievement.unlocked ? 'before:border-solid' : 'before:border-dashed'"
      ></span>
      <span v-if="masked" class="relative text-2xl">?</span>
      <img
        v-else-if="isImageIcon(achievement.icon)"
        :src="achievement.icon"
        alt=""
        class="relative size-[27px] object-contain"
        :class="{ 'opacity-65 grayscale': !achievement.unlocked }"
      />
      <component
        :is="iconComponent(achievement.icon)"
        v-else
        :size="24"
        :stroke-width="1.65"
        class="relative"
      />
      <span
        v-if="achievement.unlocked"
        class="absolute right-0 bottom-0 grid size-4 place-items-center rounded-full border border-(--paper) bg-(--seal-ink) text-(--on-seal)"
      >
        <Check :size="11" :stroke-width="3" />
      </span>
    </span>

    <span
      v-if="showProgress"
      class="h-[3px] w-10 overflow-hidden rounded-full bg-(--rule)"
      :title="`${achievement.current_progress ?? 0} / ${achievement.target_progress}`"
    >
      <span class="block h-full bg-(--earned)" :style="{ width: progressPercent + '%' }"></span>
    </span>

    <span
      class="line-clamp-2 w-full text-center text-[12px] leading-[16px] break-words"
      :class="achievement.unlocked ? 'font-semibold text-(--ink)' : 'text-(--muted)'"
    >
      {{ title }}
    </span>
    <span class="sr-only">{{
      $t(achievement.unlocked ? "settings.achievement.unlocked" : "settings.achievement.locked")
    }}</span>
  </button>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { Check } from "@lucide/vue";
import { achievementKind, type Achievement } from "@/stores/modules/ui/achievement";
import { achievementTitle } from "@/utils/achievement-i18n";
import { iconComponent, isImageIcon } from "./icons";

const props = defineProps<{ achievement: Achievement; selected?: boolean }>();
const emit = defineEmits<{ select: [achievement: Achievement] }>();

const kind = computed(() => achievementKind(props.achievement.type));
const masked = computed(() => !!props.achievement.hidden && !props.achievement.unlocked);
const title = computed(() => (masked.value ? "???" : achievementTitle(props.achievement)));

// 挑战用十六角星：外框填印章纸色并描边，内圈再加一条细线，结构与成就印章一致
const STAR: [number, number][] = [
  [50, 0],
  [62, 11],
  [85, 9],
  [89, 32],
  [100, 50],
  [88, 63],
  [87, 85],
  [64, 88],
  [50, 100],
  [36, 88],
  [13, 85],
  [12, 63],
  [0, 50],
  [11, 32],
  [15, 9],
  [38, 11],
];
const starPoints = (scale: number) =>
  STAR.map(
    ([x, y]) => `${(50 + (x - 50) * scale).toFixed(1)},${(50 + (y - 50) * scale).toFixed(1)}`,
  ).join(" ");
const starOuter = starPoints(1);
const starInner = starPoints(0.89);

const showProgress = computed(
  () =>
    !props.achievement.unlocked && !masked.value && (props.achievement.target_progress ?? 1) > 1,
);
const progressPercent = computed(() => {
  const target = props.achievement.target_progress || 1;
  return Math.min(100, ((props.achievement.current_progress ?? 0) / target) * 100);
});
</script>

<style scoped>
.achievement-node {
  --seal-ink: var(--seal-muted);
  --seal-line: var(--seal-line-muted);
  --seal-paper: var(--seal-neutral);
}
.achievement-node[data-unlocked="true"] {
  --seal-ink: var(--earned);
  --seal-line: var(--seal-line-earned);
  --seal-paper: var(--seal-earned);
}
.achievement-node[data-kind="challenge"][data-unlocked="true"] {
  --seal-ink: var(--challenge-ink);
  --seal-line: var(--challenge-line);
  --seal-paper: var(--challenge-paper);
}
/* 已解锁的成就与挑战带一圈光晕，和同为金色的进度印章区分开 */
.achievement-node[data-unlocked="true"][data-kind="achievement"] .seal,
.achievement-node[data-unlocked="true"][data-kind="challenge"] .challenge-seal {
  filter: drop-shadow(0 0 6px var(--seal-line));
}
</style>
