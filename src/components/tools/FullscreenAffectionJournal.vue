<template>
  <div
    class="journal-stage journal-view absolute inset-0 isolate flex size-full max-h-none max-w-none items-center justify-center overflow-hidden bg-transparent text-(--ink) scheme-light backdrop-blur-[24px] before:pointer-events-none before:absolute before:inset-0 before:-z-1 before:bg-[image:var(--wash)] data-[mode=dark]:scheme-dark max-md:portrait:flex-col max-md:portrait:items-stretch max-md:portrait:justify-start max-md:portrait:gap-[0.6rem]"
    :data-mode="dark ? 'dark' : 'light'"
    @click.self="emit('close')"
  >
    <div
      class="journal-ambient pointer-events-none absolute -inset-[36px] -z-2 blur-[30px]"
      aria-hidden="true"
    >
      <img
        v-if="sceneImage"
        class="ambient-scene absolute inset-0 size-full object-cover"
        :src="sceneImage"
        alt=""
      />
      <img
        v-if="portraitImage"
        class="ambient-role absolute inset-0 size-full scale-[1.4] object-contain opacity-[0.76]"
        :src="portraitImage.src"
        alt=""
      />
    </div>

    <button
      v-if="enabled"
      type="button"
      class="journal-size-toggle return-to-book absolute top-[max(8px,var(--safe-area-inset-top))] right-[max(12px,var(--safe-area-inset-right))] z-2 grid size-[34px] place-items-center rounded-full text-(--muted) hover:bg-(--button-hover) hover:text-(--ink)"
      :title="t('ui.affection.exitFullscreen')"
      :aria-label="t('ui.affection.exitFullscreen')"
      @click="emit('toggleSize')"
    >
      <Minimize2 :size="17" />
    </button>
    <div
      class="journal-panels absolute inset-0 max-md:portrait:relative max-md:portrait:inset-auto max-md:portrait:min-h-0 max-md:portrait:flex-1"
    >
      <JournalSectionPane
        class="journal-profile inset-0 flex items-center justify-center [--pane-offset:-0.75rem]"
        :class="{
          'has-details max-md:portrait:flex-col max-md:portrait:items-stretch max-md:portrait:justify-start max-md:portrait:gap-[0.6rem]':
            showDetails,
        }"
        :active="!collectionOpen"
        @click.self="emit('close')"
      >
        <PhotoDetailLayout :detail="showDetails" @close="emit('close')">
          <figure
            class="portrait relative aspect-11/16 overflow-hidden rounded-xl bg-[#74858b] shadow-2xl shadow-black/60"
            :class="
              showDetails
                ? 'w-[min(46vw,60.5vh)] max-md:portrait:w-[min(40vw,16.5dvh)] max-md:portrait:-rotate-3'
                : 'w-[min(94vw,60.5vh)]'
            "
          >
            <div
              class="portrait-image absolute inset-0 grid size-full place-items-center overflow-hidden"
            >
              <img
                v-if="sceneImage"
                class="portrait-scene absolute inset-0 size-full object-cover"
                :src="sceneImage"
                alt=""
              />
              <img
                v-if="portraitImage"
                :src="portraitImage.src"
                alt=""
                class="portrait-role absolute object-cover object-top"
                :class="
                  portraitImage.standing
                    ? 'standing-portrait top-0 left-1/2 h-[142%] w-auto max-w-none -translate-x-1/2'
                    : 'inset-0 size-full'
                "
                @error="emit('imageError', portraitImage.src)"
              />
              <span v-else aria-hidden="true" class="portrait-initial z-1 text-5xl text-white">
                {{ Array.from(role?.roleName || "")[0] || "♡" }}
              </span>
            </div>
          </figure>
          <template #controls>
            <button
              type="button"
              class="photo-action"
              :class="photoActionClass"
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
              :class="photoActionClass"
              @click="emit('close')"
            >
              {{ t("common.close") }}
            </button>
          </template>
          <template #side>
            <section :id="panelId + '-details'" class="entries-page flex h-full min-h-0 flex-col">
              <header
                class="profile-heading grid grid-cols-[minmax(0,1fr)_minmax(0,43%)] items-start gap-4 max-md:portrait:grid-cols-[minmax(0,1fr)_minmax(0,49%)] max-md:portrait:gap-[0.7rem]"
                :class="{ 'max-md:landscape:pe-[28px]': enabled && showDetails }"
              >
                <div class="profile-identity only:col-span-full">
                  <h3
                    class="entry-heading truncate text-[max(20px,1.5rem)] leading-8 font-semibold tracking-wide"
                    :title="role?.roleName"
                  >
                    {{ role?.roleName || t("ui.affection.journalTitle") }}
                  </h3>
                  <p
                    v-if="role?.roleSubTitle || sceneName"
                    class="profile-meta mt-1.5 line-clamp-2 text-sm leading-[1.4] text-(--muted)"
                  >
                    {{ [role?.roleSubTitle, sceneName].filter(Boolean).join(" · ") }}
                  </p>
                </div>
                <slot name="score" :compact="false" />
              </header>
              <div
                class="entry-panels relative mt-[clamp(0.5rem,2.2vh,1.4rem)] min-h-0 flex-1 max-md:portrait:mt-1"
              >
                <JournalSectionPane
                  class="entries-scroll readings-scroll inset-0 scrollbar-thin [scrollbar-color:var(--rule)_transparent] overflow-auto overscroll-contain py-[0.85rem] [--pane-offset:-0.75rem]"
                  :active="profileSection === 'affection'"
                >
                  <slot name="mood" :compact="false" />
                  <slot name="readings" :panel-id="panelId" :compact="false" />
                </JournalSectionPane>
                <JournalSectionPane
                  class="entries-scroll inset-0 scrollbar-thin [scrollbar-color:var(--rule)_transparent] overflow-auto overscroll-contain py-[0.85rem]"
                  :active="profileSection === 'stories'"
                >
                  <slot name="mood" :compact="false" />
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
    <nav
      v-if="showDetails"
      class="journal-sections absolute top-[calc(88%+0.4rem)] right-[max(5%,var(--safe-area-inset-right))] left-[57%] z-2 flex items-center justify-between max-md:portrait:static max-md:portrait:flex-none max-md:portrait:justify-center max-md:landscape:top-auto max-md:landscape:right-[3vw] max-md:landscape:bottom-[max(4px,var(--safe-area-inset-bottom))] max-md:landscape:left-[49vw]"
      :aria-label="t('ui.affection.journalTitle')"
    >
      <div
        ref="tabStrip"
        class="journal-tabs relative flex max-w-full flex-wrap items-center gap-[1.4rem]"
      >
        <button
          v-for="item in sections"
          :key="item.key"
          type="button"
          class="border-b-2 border-transparent py-1 text-[max(13px,0.875rem)] font-[550] text-(--muted) transition-colors duration-180 ease-[ease] aria-pressed:text-(--ink)"
          :aria-pressed="section === item.key"
          @click="selectSection(item.key)"
        >
          {{ item.label }}
        </button>
        <span
          v-if="indicatorStyle"
          class="section-indicator pointer-events-none absolute top-0 left-0 h-[2px] bg-(--ink) transition-[transform,width] duration-260 ease-[cubic-bezier(0.22,1,0.36,1)]"
          :style="indicatorStyle"
          aria-hidden="true"
        ></span>
      </div>
      <button
        v-if="collectionOpen"
        type="button"
        class="photo-action close-journal section-close max-md:portrait:absolute max-md:portrait:top-[max(8px,var(--safe-area-inset-top))] max-md:portrait:right-[calc(max(12px,var(--safe-area-inset-right))+40px)]"
        :class="photoActionClass"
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
const photoActionClass =
  "inline-flex min-h-[28px] items-center justify-center rounded-lg border border-(--rule) bg-(--button-bg) px-3 py-1 text-[max(12px,0.875rem)] leading-5 text-(--ink) hover:bg-(--button-hover)";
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
}
.journal-stage[data-mode="dark"] {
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
.journal-stage,
.journal-profile {
  padding: max(3vh, var(--safe-area-inset-top)) max(3vh, var(--safe-area-inset-right))
    max(3vh, var(--safe-area-inset-bottom)) max(3vh, var(--safe-area-inset-left));
}
.journal-collection {
  inset: max(42px, var(--safe-area-inset-top)) max(3vh, var(--safe-area-inset-right)) 12%
    max(3vh, var(--safe-area-inset-left));
}
.portrait-image {
  background: radial-gradient(ellipse at top, #c1c9bf, #6e858c 75%);
}
.entries-scroll {
  mask-image: linear-gradient(
    to bottom,
    transparent,
    #000 0.8rem,
    #000 calc(100% - 0.8rem),
    transparent
  );
}
.readings-scroll {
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
.journal-stage :deep(:focus-visible) {
  outline: 2px solid var(--binding);
  outline-offset: 2px;
}
@media (width < 48rem) and (orientation: portrait) {
  .journal-stage {
    padding: max(0.8rem, var(--safe-area-inset-top)) max(1rem, var(--safe-area-inset-right))
      max(0.65rem, var(--safe-area-inset-bottom)) max(1rem, var(--safe-area-inset-left));
  }
  .journal-profile {
    padding: 0;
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
  .has-details :deep(.photo-detail-side) {
    position: static;
    inset: auto;
    height: auto;
    width: 100%;
    flex: 1;
    min-height: 0;
    translate: none;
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
}
@media (prefers-contrast: more) {
  .entries-scroll {
    mask-image: none;
  }
}
</style>
