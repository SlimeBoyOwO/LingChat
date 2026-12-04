<template>
  <div class="compact-affection journal-view" @click.self="emit('close')">
    <div class="journal-book" :data-mode="dark ? 'dark' : 'light'">
      <div class="spread">
        <button
          type="button"
          class="book-action journal-size-toggle absolute top-3 right-12 z-10 grid size-9 place-items-center rounded-full"
          :title="t('ui.affection.enterFullscreen')"
          :aria-label="t('ui.affection.enterFullscreen')"
          @click="emit('toggleSize')"
        >
          <Maximize2 :size="16" />
        </button>
        <button
          type="button"
          autofocus
          class="book-action close-journal absolute top-3 right-3 z-10 grid size-9 place-items-center rounded-full"
          :aria-label="t('common.close')"
          @click="emit('close')"
        >
          <X :size="18" />
        </button>
        <div class="journal-pages">
          <section class="profile-page">
            <h2 class="journal-title flex items-center gap-2">
              <BookHeart :size="18" :stroke-width="1.7" />
              {{ t("ui.affection.journalTitle") }}
            </h2>
            <div class="profile-content">
              <figure v-if="role" class="portrait">
                <div class="portrait-image grid place-items-center overflow-hidden">
                  <img
                    v-if="avatarUrl"
                    :src="avatarUrl"
                    alt=""
                    class="size-full object-cover"
                    @error="emit('imageError', avatarUrl)"
                  />
                  <span v-else aria-hidden="true" class="journal-type text-4xl">
                    {{ Array.from(role.roleName)[0] || "♡" }}
                  </span>
                </div>
                <figcaption class="journal-type">{{ role.roleName }}</figcaption>
              </figure>

              <slot name="score" />
            </div>
            <slot name="mood" />
            <div class="journal-progress">
              <button
                type="button"
                data-journal-section="stories"
                :title="t('ui.affection.bondStories')"
                @click="emit('toggleSize', 'stories')"
              >
                <BookOpen :size="14" aria-hidden="true" />
                <span>{{ t("nav.adventure") }}</span>
                <span class="progress-count">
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
                data-journal-section="achievements"
                :title="t('settings.achievement.collection')"
                @click="emit('toggleSize', 'achievements')"
              >
                <Trophy :size="14" aria-hidden="true" />
                <span>{{ t("nav.achievement") }}</span>
                <span class="progress-count">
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

          <section class="entries-page">
            <slot name="readings" :panel-id="panelId" />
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
.compact-affection {
  position: absolute;
  inset: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  place-items: center;
}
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
  color-scheme: light;
  width: min(790px, calc(100% - 32px - var(--safe-area-inset-left) - var(--safe-area-inset-right)));
  max-width: none;
  max-height: none;
  overflow: visible;
  color: var(--ink);
  background: transparent;
}
.journal-book[data-mode="dark"] {
  color-scheme: dark;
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
  overflow: hidden;
  position: relative;
  border: 1px solid var(--paper-edge);
  border-radius: 5px 9px 9px 5px;
  background: var(--paper);
  box-shadow:
    var(--sheet-shadow),
    0 8px var(--binding),
    0 16px 40px #111a2852;
}
.journal-pages {
  display: grid;
  grid-template-columns: 35% minmax(0, 1fr);
  max-height: min(
    85dvh,
    calc(100dvh - 30px - var(--safe-area-inset-top) - var(--safe-area-inset-bottom))
  );
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  scrollbar-color: var(--binding) transparent;
}
.journal-type,
:slotted(.journal-type) {
  font-family: var(--font-app), Georgia, "Songti SC", SimSun, serif;
}
.profile-page {
  min-width: 0;
  padding: 26px 29px 30px;
  border-right: 1px solid var(--rule);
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
.journal-title {
  font-size: 16px;
  font-weight: 700;
  letter-spacing: 0.065em;
}
.journal-title svg {
  color: var(--binding);
}
.profile-content {
  display: flex;
  flex-direction: column;
  align-items: center;
}
.journal-progress {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 2px 14px;
  width: min(100%, 185px);
  margin: 8px auto 0;
}
.journal-progress button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding-block: 4px;
  color: var(--ink);
  font-size: max(12px, 0.8rem);
}
.journal-progress svg {
  color: var(--binding);
  flex-shrink: 0;
}
.progress-count {
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}
.journal-progress button:hover,
.journal-progress button:focus-visible {
  color: var(--rose);
}
.portrait {
  position: relative;
  width: min(160px, 88%);
  margin: 32px 0 24px;
  padding: 7px 7px 0;
  transform: rotate(-3deg);
  background: #fffef9;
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
.portrait-image {
  aspect-ratio: 1;
  color: #4c6268;
  background: #e5e9e5;
}
.portrait figcaption {
  color: #343c42;
  padding: 6px 3px 8px;
  overflow-wrap: anywhere;
  text-align: center;
  font-weight: 700;
  font-size: 20px;
  line-height: 1.3;
}
:slotted(.score-block) {
  width: 100%;
  max-width: 185px;
}
:slotted(.score-label),
:slotted(.progress-note),
:slotted(.mood-note) {
  color: var(--muted);
  font-size: 13px;
  line-height: 1.5;
}
:slotted(.score) {
  color: var(--ink);
  font-size: 52px;
  line-height: 1.04;
  font-weight: 500;
}
:slotted(.tier-name) {
  color: var(--rose);
  font-size: 16px;
  font-weight: 650;
}
:slotted(.tier-name.troubled),
:slotted(.mood-note) {
  color: var(--troubled);
}
:slotted(.tier-track) {
  background: var(--rule);
}
:slotted(.tier-track > div) {
  background: var(--binding);
}
:slotted(.progress-note) {
  margin-top: 7px;
}
:slotted(.mood-note) {
  margin-top: 16px;
}
.entries-page {
  min-width: 0;
  padding: 22px 32px 17px;
  background: linear-gradient(to right, #5b4b320c, transparent 13px);
}
.book-action {
  color: var(--muted);
  background: var(--paper);
  cursor: pointer;
}
.book-action:hover,
.book-action:focus-visible {
  background: color-mix(in srgb, var(--ink) 9%, var(--paper));
  color: var(--ink);
}
:slotted(.sheet-tabs) {
  padding-right: 60px;
  border-bottom: 1px solid var(--rule);
}
:slotted(.sheet-tabs button),
:slotted(.single-title) {
  font-weight: 650;
  font-size: 16px;
  line-height: 1.4;
}
:slotted(.sheet-tabs button) {
  position: relative;
  padding: 3px 0 10px;
  color: var(--muted);
  cursor: pointer;
}
:slotted(.sheet-tabs button[aria-selected="true"]) {
  color: var(--rose);
}
:slotted(.sheet-tabs button[aria-selected="true"]::after) {
  content: "";
  position: absolute;
  bottom: -1px;
  left: 0;
  right: 0;
  height: 3px;
  background: var(--rose);
}
:slotted(.single-title) {
  padding-block: 3px 10px;
}
:slotted(.reading) {
  min-height: 54px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 8px 0;
  border-bottom: 1px solid var(--rule);
}
:slotted(.reading-name),
:slotted(.reading-description) {
  display: block;
}
:slotted(.reading-name) {
  font-size: 15px;
  line-height: 1.4;
  font-weight: 650;
}
:slotted(.reading-description) {
  color: var(--muted);
  font-size: 12px;
  line-height: 1.45;
  margin-top: 2px;
}
:slotted(.reading-value) {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--rose);
  font-weight: 650;
  font-size: 18px;
}
:slotted(.reading-value > span:last-child) {
  min-width: 2.5ch;
  text-align: right;
}
:slotted(.reading-track) {
  width: clamp(35px, 5vw, 68px);
  height: 3px;
  background: var(--track);
}
:slotted(.reading-track i) {
  display: block;
  height: 100%;
  background: currentColor;
  opacity: 0.7;
  transition: width 0.25s ease;
}
:slotted(.feelings-list .reading-value),
:slotted(.reading-value.below) {
  color: var(--cool);
}
:slotted(.reading-value.overflow) {
  font-weight: 800;
}
:slotted(.change-note) {
  border-left: 2px solid var(--binding);
  margin-top: 17px;
  padding-left: 12px;
  font-size: 13px;
  line-height: 1.55;
}
:slotted(.change-up) {
  color: var(--improved);
}
:slotted(.change-down) {
  color: var(--rose);
}
:slotted(.journal-help) {
  color: var(--muted);
  margin-top: 11px;
  font-size: 13px;
  line-height: 1.55;
}
:slotted(.journal-help summary) {
  min-height: 30px;
}
:slotted(.journal-help summary:hover) {
  color: var(--ink);
}
:slotted(.journal-help[open] .help-chevron) {
  transform: rotate(180deg);
}
:slotted(.empty-entry) {
  padding: 44px 0;
  color: var(--muted);
  font-size: 15px;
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
    grid-template-columns: 1fr;
    max-height: calc(100dvh - 40px - var(--safe-area-inset-top) - var(--safe-area-inset-bottom));
  }
  .profile-page {
    border-right: 0;
    border-bottom: 1px solid var(--rule);
    padding: 17px 22px 18px;
  }
  .profile-content {
    flex-direction: row;
    gap: clamp(16px, 6vw, 35px);
    margin-top: 18px;
  }
  .journal-progress {
    width: 100%;
    justify-content: center;
    margin-top: 8px;
  }
  .portrait {
    flex: 0 0 32%;
    max-width: 110px;
    margin: 0;
    padding: 5px 5px 0;
  }
  .portrait figcaption {
    font-size: 16px;
    padding: 3px 2px 5px;
  }
  :slotted(.score-block) {
    min-width: 0;
  }
  :slotted(.score) {
    font-size: 42px;
  }
  .entries-page {
    padding: 13px 22px;
  }
  :slotted(.sheet-tabs) {
    padding-right: 0;
  }
  :slotted(.reading) {
    min-height: 46px;
    padding-block: 6px;
  }
  .book-action {
    background: transparent;
  }
}
@media (prefers-reduced-motion: reduce) {
  .heartbeat {
    animation: none;
  }
  :slotted(.reading-track i) {
    transition: none;
  }
}
</style>
