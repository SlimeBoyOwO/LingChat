<template>
  <div
    class="compact-affection journal-view absolute inset-0 grid grid-cols-1 place-items-center"
    @click.self="emit('close')"
  >
    <div
      class="journal-book max-h-none max-w-none overflow-visible bg-transparent text-(--ink) scheme-light data-[mode=dark]:scheme-dark"
      :data-mode="dark ? 'dark' : 'light'"
    >
      <div
        class="spread relative overflow-hidden rounded-[5px_9px_9px_5px] border border-(--paper-edge) bg-(--paper)"
      >
        <button
          type="button"
          class="journal-size-toggle right-12"
          :class="bookActionClass"
          :title="t('ui.affection.enterFullscreen')"
          :aria-label="t('ui.affection.enterFullscreen')"
          @click="emit('toggleSize')"
        >
          <Maximize2 :size="16" />
        </button>
        <button
          type="button"
          autofocus
          class="close-journal right-3"
          :class="bookActionClass"
          :aria-label="t('common.close')"
          @click="emit('close')"
        >
          <X :size="18" />
        </button>
        <div
          class="journal-pages journal-narrow:grid-cols-[1fr] grid scrollbar-thin [scrollbar-color:var(--binding)_transparent] grid-cols-[35%_minmax(0,1fr)] overflow-y-auto overscroll-contain"
        >
          <section
            class="profile-page journal-narrow:border-r-0 journal-narrow:border-b journal-narrow:px-[22px] journal-narrow:pt-[17px] journal-narrow:pb-[18px] min-w-0 border-r border-(--rule) px-[29px] pt-[26px] pb-[30px]"
          >
            <h2 class="flex items-center gap-2 text-[16px] font-bold tracking-[0.065em]">
              <BookHeart :size="18" :stroke-width="1.7" class="text-(--binding)" />
              {{ t("ui.affection.journalTitle") }}
            </h2>
            <div
              class="journal-narrow:mt-[18px] journal-narrow:flex-row journal-narrow:gap-[clamp(16px,6vw,35px)] flex flex-col items-center"
            >
              <figure
                v-if="role"
                class="portrait journal-narrow:m-0 journal-narrow:max-w-[110px] journal-narrow:flex-[0_0_32%] journal-narrow:px-[5px] journal-narrow:pt-[5px] relative mt-[32px] mb-[24px] w-[min(160px,88%)] -rotate-3 bg-[#fffef9] px-[7px] pt-[7px]"
              >
                <div
                  class="portrait-image grid aspect-square place-items-center overflow-hidden bg-[#e5e9e5] text-[#4c6268]"
                >
                  <img
                    v-if="avatarUrl"
                    :src="avatarUrl"
                    alt=""
                    class="size-full object-cover"
                    @error="emit('imageError', avatarUrl)"
                  />
                  <span v-else aria-hidden="true" class="font-journal text-4xl">
                    {{ Array.from(role.roleName)[0] || "♡" }}
                  </span>
                </div>
                <figcaption
                  class="font-journal journal-narrow:px-[2px] journal-narrow:pt-[3px] journal-narrow:pb-[5px] journal-narrow:text-[16px] px-[3px] pt-[6px] pb-[8px] text-center text-[20px] leading-[1.3] font-bold wrap-anywhere text-[#343c42]"
                >
                  {{ role.roleName }}
                </figcaption>
              </figure>

              <slot name="score" :compact="true" />
            </div>
            <slot name="mood" :compact="true" />
            <div
              class="journal-progress journal-narrow:max-w-none journal-narrow:justify-center mx-auto mt-[8px] flex w-full max-w-[185px] flex-wrap items-baseline gap-x-[14px] gap-y-[2px]"
            >
              <button
                type="button"
                :class="progressLinkClass"
                data-journal-section="stories"
                :title="t('ui.affection.bondStories')"
                @click="emit('toggleSize', 'stories')"
              >
                <BookOpen class="shrink-0 text-(--binding)" :size="14" aria-hidden="true" />
                <span>{{ t("nav.adventure") }}</span>
                <span class="text-(--muted) tabular-nums">
                  <template v-if="storyProgress?.total"
                    ><span class="sr-only"
                      >{{ t("settings.adventurePanel.status.completed") }} </span
                    >{{ storyProgress.completed }}/{{ storyProgress.total }}</template
                  >
                  <template v-else>{{
                    storyProgress ? t("ui.affection.noEntries") : "—"
                  }}</template>
                </span>
              </button>
              <button
                type="button"
                :class="progressLinkClass"
                data-journal-section="achievements"
                :title="t('settings.achievement.collection')"
                @click="emit('toggleSize', 'achievements')"
              >
                <Trophy class="shrink-0 text-(--binding)" :size="14" aria-hidden="true" />
                <span>{{ t("nav.achievement") }}</span>
                <span class="text-(--muted) tabular-nums">
                  <template v-if="achievements.tree.length"
                    ><span class="sr-only">{{ t("settings.achievement.unlocked") }} </span
                    >{{ achievements.collectionProgress.unlocked }}/{{
                      achievements.collectionProgress.total
                    }}</template
                  >
                  <template v-else>—</template>
                </span>
              </button>
            </div>
          </section>

          <section
            class="entries-page journal-narrow:px-[22px] journal-narrow:py-[13px] min-w-0 px-[32px] pt-[22px] pb-[17px]"
          >
            <slot name="readings" :panel-id="panelId" :compact="true" />
          </section>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, useId, watch } from "vue";
import { BookHeart, BookOpen, Maximize2, Trophy, X } from "@lucide/vue";
import { useI18n } from "vue-i18n";
import type { GameRole } from "@/stores/modules/game/state";
import { useAdventureStore } from "@/stores/modules/adventure";
import { useAchievementStore } from "@/stores/modules/ui/achievement";

const props = defineProps<{ dark: boolean; role?: GameRole; avatarUrl: string }>();
const emit = defineEmits<{
  close: [];
  toggleSize: [section?: "stories" | "achievements"];
  imageError: [src: string];
}>();
const { t } = useI18n();
const panelId = useId();
const bookActionClass =
  "absolute top-3 z-10 grid size-9 cursor-pointer place-items-center rounded-full bg-(--paper) text-(--muted) hover:bg-(--action-hover) hover:text-(--ink) focus-visible:bg-(--action-hover) focus-visible:text-(--ink) journal-narrow:bg-transparent";
const progressLinkClass =
  "inline-flex items-center gap-[4px] py-[4px] text-[max(12px,0.8rem)] hover:text-(--rose) focus-visible:text-(--rose)";
const adventures = useAdventureStore();
const achievements = useAchievementStore();
const storyProgress = computed(() =>
  props.role?.character_folder === adventures.loadedCharacterFolder
    ? { completed: adventures.completedCount, total: adventures.currentCharacterAdventures.length }
    : null,
);
watch(
  () => props.role?.character_folder,
  async (folder) => {
    if (folder) {
      try {
        await adventures.fetchCharacterAdventures(folder);
      } catch {
        /* 读取失败时显示占位，入口仍可打开剧情页。 */
      }
    }
  },
  { immediate: true },
);
onMounted(() => achievements.fetchAchievements());
</script>

<style scoped>
.journal-book {
  --ink: #343c42;
  --muted: #626b70;
  --rose: #944d60;
  --binding: color-mix(in srgb, var(--accent-color) 29%, #53676b);
  --rule: #d9d6cc;
  --paper: #fcfaf3;
  --profile-paper: #f1f0e6;
  --paper-edge: #d1cdbf;
  --grid-ink: #526e6e0b;
  --track: #e8e2da;
  --cool: #486774;
  --troubled: #765465;
  --improved: #426854;
  --sheet-shadow: 0 3px #e6e1d4, 0 4px #bcb8aa, 0 6px #ddd8cc;
  --action-hover: color-mix(in srgb, var(--ink) 9%, var(--paper));
  width: min(790px, calc(100% - 32px - var(--safe-area-inset-left) - var(--safe-area-inset-right)));
}
.journal-book[data-mode="dark"] {
  --ink: #f0eae3;
  --muted: #b7bcc3;
  --rose: #f0acc1;
  --binding: color-mix(in srgb, var(--accent-color) 40%, #829a9c);
  --rule: #49515a;
  --paper: #272b32;
  --profile-paper: #20272c;
  --paper-edge: #51565c;
  --grid-ink: #bfd8dc0c;
  --track: #47464b;
  --cool: #9dc9df;
  --troubled: #e3a8bc;
  --improved: #9bd3aa;
  --sheet-shadow: 0 3px #363b41, 0 4px #55595c, 0 6px #32363b;
}
.spread {
  box-shadow:
    var(--sheet-shadow),
    0 8px var(--binding),
    0 16px 40px #111a2852;
}
.journal-pages {
  max-height: min(
    85dvh,
    calc(100dvh - 30px - var(--safe-area-inset-top) - var(--safe-area-inset-bottom))
  );
}
.profile-page {
  background-color: color-mix(in srgb, var(--accent-color) 8%, var(--profile-paper));
  background-image:
    linear-gradient(to left, #44545016, transparent 12px),
    linear-gradient(var(--grid-ink) 1px, transparent 1px),
    linear-gradient(90deg, var(--grid-ink) 1px, transparent 1px);
  background-size:
    auto,
    15px 15px,
    15px 15px;
}
.portrait {
  box-shadow:
    0 1px 2px #41444132,
    1px 4px 8px #41444117;
}
.portrait::before {
  content: "";
  position: absolute;
  z-index: 1;
  width: 43%;
  height: 15px;
  top: -7px;
  left: 28%;
  transform: rotate(3deg);
  background: repeating-linear-gradient(98deg, #ffffff22 0 2px, transparent 2px 4px), #ddc998b3;
  clip-path: polygon(0 2%, 100% 0, 98% 28%, 100% 61%, 98% 100%, 0 97%, 2% 57%);
}
.entries-page {
  background: linear-gradient(to right, #5b4b320c, transparent 13px);
}
.journal-book :deep(:focus-visible) {
  outline: 2px solid var(--binding);
  outline-offset: 2px;
}
@media (max-width: 600px) {
  .journal-book {
    width: calc(100% - 24px - var(--safe-area-inset-left) - var(--safe-area-inset-right));
  }
  .journal-pages {
    max-height: calc(100dvh - 40px - var(--safe-area-inset-top) - var(--safe-area-inset-bottom));
  }
}
</style>
