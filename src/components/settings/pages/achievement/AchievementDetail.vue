<template>
  <dialog
    ref="note"
    class="achievement-note fixed inset-0 m-auto max-h-none w-[min(440px,calc(100%-2rem))] max-w-none overflow-visible border-0 bg-transparent p-0 text-(--ink) backdrop:bg-[#181e2080] backdrop:backdrop-blur-[2px]"
    :aria-labelledby="titleId"
    @click.self="note?.close()"
    @keydown.esc.prevent.stop="note?.close()"
    @cancel.stop.prevent="note?.close()"
    @keydown.stop
    @touchstart.stop
    @touchend.stop
    @close="emit('close')"
  >
    <article
      class="note-paper max-h-[calc(100dvh-3rem)] scrollbar-thin overflow-y-auto overscroll-contain rounded-sm border border-(--rule) bg-(--note) px-5 pt-6 pb-4 sm:px-7"
    >
      <header class="flex items-center gap-3 border-b border-(--rule) pb-3">
        <span
          class="grid size-10 shrink-0 place-items-center rounded-full border border-current text-(--rose)"
          aria-hidden="true"
        >
          <span v-if="masked" class="font-serif text-xl">?</span>
          <img
            v-else-if="isImageIcon(achievement.icon)"
            :src="achievement.icon"
            alt=""
            class="size-6 object-contain"
          />
          <component :is="iconComponent(achievement.icon)" v-else :size="22" :stroke-width="1.6" />
        </span>
        <div class="min-w-0 flex-1">
          <span class="text-xs font-medium text-(--rose)">
            {{ $t(`settings.achievement.kinds.${kind}`) }}
          </span>
          <h3 :id="titleId" class="font-journal text-xl leading-tight font-bold break-words">
            {{ title }}
          </h3>
        </div>
        <button
          type="button"
          autofocus
          class="grid size-8 shrink-0 place-items-center self-start rounded-full text-(--muted) hover:bg-(--ink)/10"
          :aria-label="$t('common.close')"
          @click="note?.close()"
        >
          <X :size="18" />
        </button>
      </header>

      <dl
        class="my-4 grid grid-cols-[minmax(0,2fr)_minmax(0,1fr)] gap-4 border-b border-(--rule) pb-4"
      >
        <div>
          <dt class="mb-1 text-sm font-bold text-(--earned)">
            {{ $t("settings.achievement.task") }}
          </dt>
          <dd class="text-sm leading-6 break-words">{{ requirement }}</dd>
          <dd
            v-if="!masked && (achievement.target_progress ?? 1) > 1"
            class="mt-1 text-xs text-(--muted) tabular-nums"
          >
            {{ achievement.current_progress ?? 0 }} / {{ achievement.target_progress }}
          </dd>
        </div>
        <div class="border-l border-(--rule) pl-4">
          <dt class="mb-1 text-sm font-bold text-(--rose)">
            {{ $t("settings.achievement.reward") }}
          </dt>
          <dd class="text-sm leading-6 text-(--muted)">
            {{ $t("settings.achievement.noReward") }}
          </dd>
        </div>
      </dl>

      <p class="note-description text-sm leading-7 break-words whitespace-pre-line">
        {{ description }}
      </p>
      <p
        class="mt-4 flex items-center gap-1.5 text-xs"
        :class="achievement.unlocked ? 'text-(--earned)' : 'text-(--muted)'"
      >
        <component
          :is="achievement.unlocked ? CircleCheck : LockKeyhole"
          :size="14"
          aria-hidden="true"
        />
        {{
          achievement.unlocked && unlockedAt
            ? $t("settings.achievement.unlockedAt", { time: unlockedAt })
            : $t(
                achievement.unlocked
                  ? "settings.achievement.unlocked"
                  : "settings.achievement.locked",
              )
        }}
      </p>
    </article>
  </dialog>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, useId } from "vue";
import { CircleCheck, LockKeyhole, X } from "@lucide/vue";
import { achievementKind, type Achievement } from "@/stores/modules/ui/achievement";
import { achievementTitle, achievementDescription } from "@/utils/achievement-i18n";
import { iconComponent, isImageIcon } from "./icons";

const props = defineProps<{ achievement: Achievement }>();
const emit = defineEmits<{ close: [] }>();
const note = ref<HTMLDialogElement | null>(null);
const titleId = useId();
onMounted(() => note.value?.showModal());

const kind = computed(() => achievementKind(props.achievement.type));
const masked = computed(() => !!props.achievement.hidden && !props.achievement.unlocked);
const title = computed(() => (masked.value ? "???" : achievementTitle(props.achievement)));
const description = computed(() =>
  masked.value ? props.achievement.description : achievementDescription(props.achievement),
);
const requirement = computed(() => props.achievement.requirement || description.value);
const unlockedAt = computed(() =>
  props.achievement.unlocked_at ? new Date(props.achievement.unlocked_at).toLocaleString() : "",
);
</script>

<style scoped>
.achievement-note::before {
  content: "";
  position: absolute;
  top: -9px;
  left: calc(50% - 37px);
  width: 74px;
  height: 19px;
  transform: rotate(-3deg);
  background: var(--tape);
  pointer-events: none;
}
.note-paper {
  box-shadow:
    0 2px var(--edge),
    1px 10px 30px #22251c3d;
}
.note-description {
  background: repeating-linear-gradient(
    transparent 0 calc(1.75rem - 1px),
    var(--ruling) calc(1.75rem - 1px) 1.75rem
  );
}
</style>
