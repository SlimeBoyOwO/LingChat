<template>
  <div
    class="journal-stage journal-view"
    :data-mode="dark ? 'dark' : 'light'"
    @click.self="emit('close')"
  >
    <div class="journal-ambient" aria-hidden="true">
      <img v-if="sceneImage" class="ambient-scene" :src="sceneImage" alt="" />
      <img v-if="portraitImage" class="ambient-role" :src="portraitImage.src" alt="" />
    </div>

    <button
      v-if="enabled"
      type="button"
      class="journal-size-toggle return-to-book"
      :title="t('ui.affection.exitFullscreen')"
      :aria-label="t('ui.affection.exitFullscreen')"
      @click="emit('toggleSize')"
    >
      <Minimize2 :size="17" />
    </button>
    <div class="journal-panels">
      <JournalSectionPane
        class="journal-profile"
        :class="{ 'has-details': showDetails }"
        :active="!collectionOpen"
        @click.self="emit('close')"
      >
        <PhotoDetailLayout :detail="showDetails" @close="emit('close')">
          <figure class="portrait">
            <div class="portrait-image grid place-items-center overflow-hidden">
              <img v-if="sceneImage" class="portrait-scene" :src="sceneImage" alt="" />
              <img
                v-if="portraitImage"
                :src="portraitImage.src"
                alt=""
                class="portrait-role"
                :class="{ 'standing-portrait': portraitImage.standing }"
                @error="emit('imageError', portraitImage.src)"
              />
              <span v-else aria-hidden="true" class="portrait-initial text-5xl">
                {{ Array.from(role?.roleName || "")[0] || "♡" }}
              </span>
            </div>
          </figure>
          <template #controls>
            <button
              type="button"
              class="photo-action"
              :aria-expanded="showDetails"
              :aria-controls="panelId + '-details'"
              @click="showDetails = !showDetails"
            >
              {{
                t(
                  showDetails
                    ? "settings.adventure.album.hideDetails"
                    : "settings.adventure.album.details",
                )
              }}
            </button>
            <button
              type="button"
              autofocus
              class="photo-action close-journal"
              @click="emit('close')"
            >
              {{ t("common.close") }}
            </button>
          </template>
          <template #side>
            <section :id="panelId + '-details'" class="entries-page">
              <header class="profile-heading">
                <div class="profile-identity">
                  <h3 class="entry-heading truncate" :title="role?.roleName">
                    {{ role?.roleName || t("ui.affection.journalTitle") }}
                  </h3>
                  <p v-if="role?.roleSubTitle || sceneName" class="profile-meta">
                    {{ [role?.roleSubTitle, sceneName].filter(Boolean).join(" · ") }}
                  </p>
                </div>
                <slot name="score" />
              </header>
              <div class="entry-panels">
                <JournalSectionPane
                  class="entries-scroll readings-scroll"
                  :active="profileSection === 'affection'"
                >
                  <slot name="mood" />
                  <slot name="readings" :panel-id="panelId" />
                </JournalSectionPane>
                <JournalSectionPane class="entries-scroll" :active="profileSection === 'stories'">
                  <slot name="mood" />
                  <JournalStories
                    :role="role"
                    @close="emit('close')"
                    @characters="goToCharacters"
                  />
                </JournalSectionPane>
              </div>
            </section>
          </template>
        </PhotoDetailLayout>
      </JournalSectionPane>
      <JournalSectionPane
        class="journal-collection"
        :active="collectionOpen"
        @click.self="emit('close')"
      >
        <SettingsAchievement embedded class="h-full min-h-0 w-full" />
      </JournalSectionPane>
    </div>
    <nav v-if="showDetails" class="journal-sections" :aria-label="t('ui.affection.journalTitle')">
      <div ref="tabStrip" class="journal-tabs">
        <button
          v-for="item in sections"
          :key="item.key"
          type="button"
          :aria-pressed="section === item.key"
          @click="selectSection(item.key)"
        >
          {{ item.label }}
        </button>
        <span
          v-if="indicatorStyle"
          class="section-indicator"
          :style="indicatorStyle"
          aria-hidden="true"
        ></span>
      </div>
      <button
        v-if="collectionOpen"
        type="button"
        class="photo-action close-journal section-close"
        @click="emit('close')"
      >
        {{ t("common.close") }}
      </button>
    </nav>
  </div>
</template>

<script setup lang="ts">
import { computed, defineAsyncComponent, ref, useId, watch } from "vue";
import { Minimize2 } from "@lucide/vue";
import { useI18n } from "vue-i18n";
import { useUIStore } from "@/stores/modules/ui/ui";
import type { GameRole } from "@/stores/modules/game/state";
import PhotoDetailLayout from "@/components/ui/PhotoDetailLayout.vue";
import JournalSectionPane from "./JournalSectionPane.vue";

const JournalStories = defineAsyncComponent(() => import("./JournalStories.vue"));
const SettingsAchievement = defineAsyncComponent(
  () => import("@/components/settings/pages/SettingsAchievement.vue"),
);
const props = defineProps<{
  dark: boolean;
  role?: GameRole;
  portraitImage?: { src: string; standing: boolean };
  sceneImage: string;
  sceneName?: string;
  enabled: boolean;
  initialSection: JournalSection;
}>();
const emit = defineEmits<{ close: []; toggleSize: []; imageError: [src: string] }>();
const { t } = useI18n();
const uiStore = useUIStore();
const panelId = useId();
const showDetails = ref(true);
export type JournalSection = "affection" | "stories" | "achievements";
const profileSection = ref<"affection" | "stories">(
  props.initialSection === "stories" || !props.enabled ? "stories" : "affection",
);
const collectionOpen = ref(props.initialSection === "achievements");
const section = computed<JournalSection>(() =>
  collectionOpen.value ? "achievements" : profileSection.value,
);
const sections = computed(() => [
  ...(props.enabled ? [{ key: "affection" as const, label: t("ui.affection.title") }] : []),
  { key: "stories" as const, label: t("nav.adventure") },
  { key: "achievements" as const, label: t("nav.achievement") },
]);
watch(
  () => props.enabled,
  (value) => {
    if (!value) profileSection.value = "stories";
  },
);
function selectSection(key: JournalSection) {
  if (key !== "achievements") profileSection.value = key;
  collectionOpen.value = key === "achievements";
}

const tabStrip = ref<HTMLElement | null>(null);
const indicatorStyle = ref<{ width: string; transform: string }>();
function positionIndicator() {
  const selected = tabStrip.value?.querySelector<HTMLButtonElement>('[aria-pressed="true"]');
  indicatorStyle.value = selected
    ? {
        width: selected.offsetWidth + "px",
        transform: `translate(${selected.offsetLeft}px, ${selected.offsetTop + selected.offsetHeight - 2}px)`,
      }
    : undefined;
}
watch(
  [tabStrip, sections],
  ([strip], _, onCleanup) => {
    positionIndicator();
    if (!strip) return;
    const observer = new ResizeObserver(positionIndicator);
    observer.observe(strip);
    for (const tab of strip.querySelectorAll("button")) observer.observe(tab);
    onCleanup(() => observer.disconnect());
  },
  { flush: "post" },
);
watch(section, positionIndicator, { flush: "post" });
function goToCharacters() {
  emit("close");
  uiStore.setSettingsTab("character");
  uiStore.toggleSettings(true);
}
</script>

<style scoped>
.journal-stage {
  --ink: #2e363b;
  --muted: #515c60;
  --rose: #8c465d;
  --binding: #4c6d70;
  --rule: #66747745;
  --track: #64757548;
  --cool: #386476;
  --improved: #426854;
  --troubled: #784e62;
  --panel: #fffaf08c;
  --node-paper: #f7f4ec;
  --wash: linear-gradient(100deg, #dad9d166, #f2eee3d9 56%, #f6f2e9eb);
  --button-bg: #fbf8f0a8;
  --button-hover: #fffdf3e6;
  width: 100%;
  height: 100%;
  max-width: none;
  max-height: none;
  overflow: hidden;
  color: var(--ink);
  background: transparent;
  color-scheme: light;
}
.journal-stage[data-mode="dark"] {
  color-scheme: dark;
  --ink: #f4f3f6;
  --muted: #c0bcc7;
  --rose: #e9b7c6;
  --binding: #b4c9cb;
  --rule: #ffffff33;
  --track: #ffffff30;
  --cool: #b0cfdb;
  --improved: #b0d5c2;
  --troubled: #edb6c8;
  --panel: #ddd9e110;
  --node-paper: #282a34;
  --wash: radial-gradient(ellipse at 51% 53%, #05060c7a 13%, #03050bc4 72%, #010307f5 100%);
  --button-bg: #12131b66;
  --button-hover: #ffffff1a;
}
.journal-stage {
  isolation: isolate;
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
  overflow: hidden;
  padding: max(3vh, var(--safe-area-inset-top)) max(3vh, var(--safe-area-inset-right))
    max(3vh, var(--safe-area-inset-bottom)) max(3vh, var(--safe-area-inset-left));
  backdrop-filter: blur(24px);
}
.journal-ambient {
  position: absolute;
  inset: -36px;
  z-index: -2;
  pointer-events: none;
  filter: blur(30px);
}
.journal-ambient img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}
.ambient-scene {
  object-fit: cover;
}
.ambient-role {
  object-fit: contain;
  transform: scale(1.4);
  opacity: 0.76;
}
.journal-stage::before {
  content: "";
  position: absolute;
  inset: 0;
  z-index: -1;
  background: var(--wash);
  pointer-events: none;
}
.journal-panels {
  position: absolute;
  inset: 0;
}
.journal-profile {
  --pane-offset: -0.75rem;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: max(3vh, var(--safe-area-inset-top)) max(3vh, var(--safe-area-inset-right))
    max(3vh, var(--safe-area-inset-bottom)) max(3vh, var(--safe-area-inset-left));
}
.journal-collection {
  inset: max(42px, var(--safe-area-inset-top)) max(3vh, var(--safe-area-inset-right)) 12%
    max(3vh, var(--safe-area-inset-left));
}

.portrait {
  position: relative;
  width: min(94vw, 60.5vh);
  aspect-ratio: 11 / 16;
  overflow: hidden;
  border-radius: 0.75rem;
  background: #74858b;
  box-shadow: 0 25px 50px -12px rgb(0 0 0 / 0.6);
}
.has-details .portrait {
  width: min(46vw, 60.5vh);
}
.portrait-image,
.portrait-scene,
.portrait-role {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}
.portrait-image {
  background: radial-gradient(ellipse at top, #c1c9bf, #6e858c 75%);
}
.portrait-scene,
.portrait-role {
  object-fit: cover;
}
.portrait-role {
  object-position: center top;
}
.standing-portrait {
  inset: 0 auto auto 50%;
  width: auto;
  max-width: none;
  height: 142%;
  transform: translateX(-50%);
}
.portrait-initial {
  z-index: 1;
  color: white;
}
.photo-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 28px;
  padding: 0.25rem 0.75rem;
  border: 1px solid var(--rule);
  border-radius: 0.5rem;
  color: var(--ink);
  background: var(--button-bg);
  font-size: max(12px, 0.875rem);
  line-height: 1.25rem;
}
.photo-action:hover {
  background: var(--button-hover);
}
.entries-page {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.profile-heading {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 43%);
  align-items: start;
  gap: 1rem;
}
.profile-identity:only-child {
  grid-column: 1 / -1;
}
.entry-heading {
  font-size: max(20px, 1.5rem);
  line-height: 2rem;
  font-weight: 600;
  letter-spacing: 0.025em;
}
.profile-meta {
  margin-top: 0.375rem;
  color: var(--muted);
  font-size: 0.875rem;
  line-height: 1.4;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
:slotted(.score-block) {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: baseline;
  gap: 0.25rem 0.6rem;
}
:slotted(.score-label),
:slotted(.progress-note),
:slotted(.mood-note) {
  font-size: max(12px, 0.8125rem);
  line-height: 1.5;
  color: var(--muted);
}
:slotted(.score-line) {
  justify-content: flex-end;
  margin-inline-start: auto;
}
:slotted(.score) {
  font-size: 1.45rem;
  font-weight: 600;
  line-height: 1.15;
}
:slotted(.tier-name) {
  color: var(--rose);
  font-size: 0.875rem;
  font-weight: 600;
}
:slotted(.tier-name.troubled),
:slotted(.mood-note) {
  color: var(--troubled);
}
:slotted(.tier-track),
:slotted(.progress-note) {
  flex-basis: 100%;
}
:slotted(.tier-track) {
  height: 2px;
  margin-top: 2px;
  background: var(--track);
}
:slotted(.tier-track > div) {
  background: var(--binding);
}
:slotted(.progress-note) {
  text-align: end;
  font-size: max(11px, 0.75rem);
}
:slotted(.mood-note) {
  margin-bottom: 0.75rem;
}
.entry-panels {
  position: relative;
  min-height: 0;
  flex: 1;
  margin-top: clamp(0.5rem, 2.2vh, 1.4rem);
}
.entries-scroll {
  inset: 0;
  overflow: auto;
  overscroll-behavior: contain;
  padding-block: 0.85rem;
  scrollbar-width: thin;
  scrollbar-color: var(--rule) transparent;
  mask-image: linear-gradient(
    to bottom,
    transparent,
    #000 0.8rem,
    #000 calc(100% - 0.8rem),
    transparent
  );
}
.journal-sections {
  position: absolute;
  z-index: 2;
  left: 57%;
  right: max(5%, var(--safe-area-inset-right));
  top: calc(88% + 0.4rem);
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.journal-tabs {
  position: relative;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  max-width: 100%;
  gap: 1.4rem;
}
.section-indicator {
  position: absolute;
  inset: 0 auto auto 0;
  height: 2px;
  background: var(--ink);
  pointer-events: none;
  transition:
    transform 0.26s cubic-bezier(0.22, 1, 0.36, 1),
    width 0.26s cubic-bezier(0.22, 1, 0.36, 1);
}
.readings-scroll {
  --pane-offset: -0.75rem;
  mask-image: linear-gradient(
    to bottom,
    transparent,
    #000a 0.85rem,
    #000 28%,
    #000 72%,
    #000a calc(100% - 0.85rem),
    transparent
  );
}
.journal-sections button[aria-pressed],
:slotted(.sheet-tabs button) {
  border-bottom: 2px solid transparent;
  padding: 0.25rem 0;
  color: var(--muted);
  font-size: max(13px, 0.875rem);
  font-weight: 550;
}
.journal-tabs button {
  transition: color 0.18s ease;
}
.journal-tabs button[aria-pressed="true"] {
  color: var(--ink);
}
:slotted(.sheet-tabs) {
  display: flex;
  align-items: center;
  margin-bottom: 0.5rem;
}
:slotted(.sheet-tabs button[aria-selected="true"]) {
  border-color: currentColor;
  color: var(--rose);
}
:slotted(.single-title) {
  font-weight: 600;
  color: var(--ink);
}
:slotted(.reading) {
  min-height: clamp(46px, 7.4vh, 68px);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 0.5rem 0;
}
:slotted(.reading-name),
:slotted(.reading-description) {
  display: block;
}
:slotted(.reading-name) {
  color: var(--muted);
  font-size: max(12px, 0.8125rem);
  font-weight: 600;
}
:slotted(.reading-description) {
  margin-top: 0.15rem;
  font-size: max(14px, 1rem);
  line-height: 1.55;
}
:slotted(.reading-value) {
  display: flex;
  align-items: center;
  gap: 0.65rem;
  color: var(--rose);
  font-size: 1.1rem;
  font-weight: 600;
}
:slotted(.reading-value > span:last-child) {
  min-width: 2.5ch;
  text-align: end;
}
:slotted(.reading-track) {
  width: clamp(26px, 4vw, 64px);
  height: 2px;
  background: var(--track);
}
:slotted(.reading-track i) {
  display: block;
  height: 100%;
  background: currentColor;
  opacity: 0.75;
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
.journal-stage :deep(:focus-visible) {
  outline: 2px solid var(--binding);
  outline-offset: 2px;
}
@media (width < 48rem) and (orientation: portrait) {
  .journal-stage {
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    gap: 0.6rem;
    padding: max(0.8rem, var(--safe-area-inset-top)) max(1rem, var(--safe-area-inset-right))
      max(0.65rem, var(--safe-area-inset-bottom)) max(1rem, var(--safe-area-inset-left));
  }
  .journal-panels {
    position: relative;
    inset: auto;
    flex: 1;
    min-height: 0;
  }
  .journal-profile {
    padding: 0;
  }
  .journal-profile.has-details {
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    gap: 0.6rem;
  }
  .journal-collection {
    inset: 32px 0 0;
  }
  .has-details :deep(.photo-detail-subject) {
    flex: none;
    gap: 0.4rem;
    translate: none;
    rotate: none;
    scale: none;
  }
  .has-details .portrait {
    width: min(40vw, 16.5dvh);
    transform: rotate(-3deg);
  }
  .has-details :deep(.photo-detail-side) {
    position: static;
    inset: auto;
    height: auto;
    width: 100%;
    flex: 1;
    min-height: 0;
    translate: none;
  }
  .profile-heading {
    grid-template-columns: minmax(0, 1fr) minmax(0, 49%);
    gap: 0.7rem;
  }
  .entry-panels {
    margin-top: 0.25rem;
  }
  .journal-sections {
    position: static;
    justify-content: center;
    flex: none;
  }
  .section-close {
    position: absolute;
    top: max(8px, var(--safe-area-inset-top));
    right: calc(max(12px, var(--safe-area-inset-right)) + 40px);
  }
}
@media (width < 48rem) and (orientation: landscape) {
  .journal-collection {
    inset: max(36px, var(--safe-area-inset-top)) 3vw max(40px, var(--safe-area-inset-bottom));
  }
  .has-details :deep(.photo-detail-subject) {
    translate: -25vw 0;
    rotate: -3deg;
    scale: 0.88;
  }
  .has-details :deep(.photo-detail-side) {
    inset: max(10px, var(--safe-area-inset-top)) max(3vw, var(--safe-area-inset-right))
      max(40px, var(--safe-area-inset-bottom)) 49vw;
    height: auto;
  }
  .journal-sections {
    left: 49vw;
    right: 3vw;
    top: auto;
    bottom: max(4px, var(--safe-area-inset-bottom));
  }
}
@media (prefers-contrast: more) {
  .entries-scroll {
    mask-image: none;
  }
}
@media (prefers-reduced-motion: reduce) {
  .journal-stage,
  .journal-stage :deep(*),
  .heartbeat {
    animation: none !important;
    transition: none !important;
  }
}
.return-to-book {
  position: absolute;
  z-index: 2;
  top: max(8px, var(--safe-area-inset-top));
  right: max(12px, var(--safe-area-inset-right));
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  border-radius: 50%;
  color: var(--muted);
}
.return-to-book:hover {
  background: var(--button-hover);
  color: var(--ink);
}
@media (width < 48rem) and (orientation: landscape) {
  .journal-stage:has(.return-to-book) .has-details .profile-heading {
    padding-inline-end: 28px;
  }
}
</style>
