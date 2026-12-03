<template>
  <div
    class="absolute inset-0 z-20 flex items-center justify-center bg-black/40 p-4"
    @click.self="emit('close')"
  >
    <div
      class="w-full max-w-md overflow-hidden rounded-xl border bg-neutral-900/90 shadow-2xl"
      :class="kind === 'challenge' ? 'border-amber-300/40' : 'border-white/15'"
    >
      <div class="flex items-center gap-3 border-b border-white/10 px-4 py-3">
        <component
          :is="iconComponent(masked ? undefined : achievement.icon)"
          :size="20"
          :class="accentText"
        />
        <div class="min-w-0 flex-1">
          <h3 class="truncate text-base font-bold text-white">{{ title }}</h3>
          <span class="text-[11px]" :class="accentText">
            {{ $t(`settings.achievement.kinds.${kind}`) }}
          </span>
        </div>
        <button
          type="button"
          class="rounded p-1 text-white/60 hover:bg-white/10 hover:text-white"
          @click="emit('close')"
        >
          <X :size="18" />
        </button>
      </div>

      <div class="grid grid-cols-2 border-b border-white/10">
        <div class="border-r border-white/10 p-4">
          <div class="mb-2 text-center text-sm font-semibold text-indigo-300">
            {{ $t("settings.achievement.task") }}
          </div>
          <p class="text-sm leading-5 text-white/85">{{ requirement }}</p>
          <div
            v-if="!masked && (achievement.target_progress ?? 1) > 1"
            class="mt-2 font-mono text-xs text-white/60"
          >
            {{ achievement.current_progress ?? 0 }} / {{ achievement.target_progress }}
          </div>
          <div class="mt-2 text-xs" :class="achievement.unlocked ? accentText : 'text-white/40'">
            {{
              achievement.unlocked && unlockedAt
                ? $t("settings.achievement.unlockedAt", { time: unlockedAt })
                : $t("settings.achievement.locked")
            }}
          </div>
        </div>
        <div class="p-4">
          <div class="mb-2 text-center text-sm font-semibold text-amber-300">
            {{ $t("settings.achievement.reward") }}
          </div>
          <p class="text-center text-sm text-white/50">{{ $t("settings.achievement.noReward") }}</p>
        </div>
      </div>

      <p class="px-4 py-4 text-sm leading-6 whitespace-pre-line text-white/80">{{ description }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { X } from "@lucide/vue";
import { achievementKind, type Achievement } from "@/stores/modules/ui/achievement";
import { achievementTitle, achievementDescription } from "@/utils/achievement-i18n";
import { iconComponent } from "./icons";

const props = defineProps<{ achievement: Achievement }>();
const emit = defineEmits<{ close: [] }>();

const kind = computed(() => achievementKind(props.achievement.type));
const masked = computed(() => !!props.achievement.hidden && !props.achievement.unlocked);
const title = computed(() => (masked.value ? "???" : achievementTitle(props.achievement)));
const description = computed(() =>
  masked.value ? props.achievement.description : achievementDescription(props.achievement),
);
const requirement = computed(() => props.achievement.requirement || description.value);
const accentText = computed(() =>
  kind.value === "challenge" ? "text-amber-300" : "text-emerald-300",
);
const unlockedAt = computed(() =>
  props.achievement.unlocked_at ? new Date(props.achievement.unlocked_at).toLocaleString() : "",
);
</script>
