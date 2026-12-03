<template>
  <button
    type="button"
    class="group flex w-24 flex-col items-center gap-1.5 focus:outline-none"
    :title="title"
    @click="emit('select', achievement)"
  >
    <div
      class="relative flex h-16 w-16 items-center justify-center transition-transform duration-200 group-hover:scale-110"
      :class="[frameClass, selected ? 'scale-110' : '']"
      :style="clipStyle"
    >
      <div
        class="absolute flex items-center justify-center"
        :class="[innerClass, kind === 'challenge' ? 'inset-[3px]' : 'inset-0']"
        :style="clipStyle"
      >
        <span v-if="masked" class="text-2xl font-bold text-purple-200/80">?</span>
        <img
          v-else-if="isImageIcon(achievement.icon)"
          :src="achievement.icon"
          class="h-9 w-9 object-contain"
          :class="{ 'opacity-40 grayscale': !achievement.unlocked }"
        />
        <component :is="iconComponent(achievement.icon)" v-else :size="28" :class="iconClass" />
      </div>
    </div>

    <div
      v-if="showProgress"
      class="h-1 w-14 overflow-hidden rounded-full bg-white/15"
      :title="`${achievement.current_progress ?? 0} / ${achievement.target_progress}`"
    >
      <div class="h-full bg-emerald-300/80" :style="{ width: progressPercent + '%' }"></div>
    </div>

    <span
      class="line-clamp-2 w-full text-center text-xs leading-4"
      :class="achievement.unlocked ? 'text-white' : 'text-white/60'"
    >
      {{ title }}
    </span>
  </button>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { achievementKind, type Achievement } from "@/stores/modules/ui/achievement";
import { achievementTitle } from "@/utils/achievement-i18n";
import { iconComponent, isImageIcon } from "./icons";

const props = defineProps<{ achievement: Achievement; selected?: boolean }>();
const emit = defineEmits<{ select: [achievement: Achievement] }>();

const kind = computed(() => achievementKind(props.achievement.type));
const masked = computed(() => !!props.achievement.hidden && !props.achievement.unlocked);
const title = computed(() => (masked.value ? "???" : achievementTitle(props.achievement)));

// 挑战用八角尖框，进度为圆形，成就为圆角方形
const CHALLENGE_CLIP =
  "polygon(50% 0%, 62% 14%, 85% 15%, 86% 38%, 100% 50%, 86% 62%, 85% 85%, 62% 86%, 50% 100%, 38% 86%, 15% 85%, 14% 62%, 0% 50%, 14% 38%, 15% 15%, 38% 14%)";
const clipStyle = computed(() =>
  kind.value === "challenge" ? { clipPath: CHALLENGE_CLIP } : undefined,
);

const frameClass = computed(() => {
  const shape =
    kind.value === "progress" ? "rounded-full" : kind.value === "achievement" ? "rounded-2xl" : "";
  if (kind.value === "challenge") {
    return props.achievement.unlocked ? "bg-amber-300" : "bg-white/25";
  }
  const ring = props.achievement.unlocked
    ? "border-2 border-emerald-300 shadow-[0_0_14px_rgba(52,211,153,0.45)]"
    : masked.value
      ? "border-2 border-purple-300/50"
      : "border-2 border-white/25";
  return `${shape} ${ring}`;
});

const innerClass = computed(() => {
  const shape =
    kind.value === "progress" ? "rounded-full" : kind.value === "achievement" ? "rounded-2xl" : "";
  if (masked.value) return `${shape} bg-purple-900/50`;
  if (!props.achievement.unlocked) return `${shape} bg-black/45`;
  return kind.value === "challenge" ? "bg-amber-900/80" : `${shape} bg-emerald-900/60`;
});

const iconClass = computed(() => {
  if (!props.achievement.unlocked) return "text-white/35";
  return kind.value === "challenge" ? "text-amber-200" : "text-emerald-200";
});

const showProgress = computed(
  () =>
    !props.achievement.unlocked && !masked.value && (props.achievement.target_progress ?? 1) > 1,
);
const progressPercent = computed(() => {
  const target = props.achievement.target_progress || 1;
  return Math.min(100, ((props.achievement.current_progress ?? 0) / target) * 100);
});
</script>
