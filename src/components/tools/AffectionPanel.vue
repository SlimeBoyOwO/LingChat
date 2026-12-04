<template>
  <Button
    v-if="entry === 'toolbar' && enabled"
    v-show="!uiStore.showSettings"
    type="nav"
    :active="open"
    :aria-label="t('ui.affection.title')"
    aria-haspopup="dialog"
    @click="openJournal"
  >
    <HeartLiquid
      :value="average"
      :negative="negativePeak"
      :size="18"
      :wave="settingsStore.affectionWaveEnabled"
      :class="{ heartbeat: settingsStore.affectionHeartbeatEnabled }"
      :style="heartbeatStyle"
    />
    <span class="hidden text-lg font-bold xl:block">
      {{ tier ? t("ui.affection.tier." + tier.key) : t("ui.affection.title") }}
    </span>
  </Button>

  <Button v-else-if="entry === 'stories'" type="big" aria-haspopup="dialog" @click="openJournal">
    <BookHeart :size="18" /> {{ t("ui.affection.openJournal") }} <ChevronRight :size="15" />
  </Button>

  <Teleport to="body">
    <dialog
      ref="journal"
      :data-mode="appearance.affectionDarkMode ? 'dark' : 'light'"
      :aria-labelledby="titleId"
      class="affection-journal fixed inset-0 m-0 border-0 p-0"
      @cancel.self.prevent="close"
      @close="onClosed"
      @keydown.stop
      @touchstart.stop
      @touchend.stop
    >
      <Transition name="journal-fade" @after-leave="finishClose">
        <div
          v-if="visible"
          class="journal-stage"
          :class="{
            'has-details': showDetails && section !== 'achievements',
            'collection-open': section === 'achievements',
          }"
          @click.self="close"
        >
          <div class="journal-ambient" aria-hidden="true">
            <img v-if="sceneImage" class="ambient-scene" :src="sceneImage" alt="" />
            <img v-if="avatarUrl" class="ambient-role" :src="avatarUrl" alt="" />
          </div>
          <h2 :id="titleId" class="sr-only">{{ t("ui.affection.journalTitle") }}</h2>
          <SettingsAchievement
            v-if="section === 'achievements'"
            embedded
            class="min-h-0 w-full flex-1"
          />
          <PhotoDetailLayout v-else :detail="showDetails" @close="close">
            <figure class="portrait">
              <div class="portrait-image grid place-items-center overflow-hidden">
                <img v-if="sceneImage" class="portrait-scene" :src="sceneImage" alt="" />
                <img
                  v-if="avatarUrl"
                  :src="avatarUrl"
                  alt=""
                  class="portrait-role"
                  @error="avatarUrl = ''"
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
                :aria-controls="titleId + '-details'"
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
              <button type="button" autofocus class="photo-action close-journal" @click="close">
                {{ t("common.close") }}
              </button>
            </template>
            <template #side>
              <section :id="titleId + '-details'" class="entries-page">
                <header class="profile-heading">
                  <div class="profile-identity">
                    <h3 class="entry-heading truncate" :title="role?.roleName">
                      {{ role?.roleName || t("ui.affection.journalTitle") }}
                    </h3>
                    <p
                      v-if="role?.roleSubTitle || gameStore.currentScene?.scene_name"
                      class="profile-meta"
                    >
                      {{
                        [role?.roleSubTitle, gameStore.currentScene?.scene_name]
                          .filter(Boolean)
                          .join(" · ")
                      }}
                    </p>
                  </div>
                  <div v-if="enabled && tier && average !== null" class="score-block">
                    <p class="score-label">{{ t("ui.affection.average") }}</p>
                    <div class="score-line flex flex-wrap items-baseline gap-x-3">
                      <strong class="score tabular-nums">{{ average }}</strong>
                      <span
                        class="tier-name inline-flex items-center gap-1.5"
                        :class="{ troubled: negativePeak > 60 }"
                      >
                        <HeartLiquid
                          v-if="open"
                          class="heartbeat self-center"
                          :style="heartbeatStyle"
                          :value="average"
                          :negative="negativePeak"
                          :wave="settingsStore.affectionWaveEnabled"
                          :size="16"
                        />
                        {{ t("ui.affection.tier." + tier.key) }}
                      </span>
                    </div>
                    <template v-if="nextTier">
                      <div class="tier-track overflow-hidden rounded-full" aria-hidden="true">
                        <div class="h-full" :style="{ width: nextTier.progress + '%' }"></div>
                      </div>
                      <p class="progress-note">
                        {{
                          t("ui.affection.nextTier", {
                            tier: t("ui.affection.tier." + nextTier.key),
                            points: nextTier.points,
                          })
                        }}
                      </p>
                    </template>
                    <p v-else class="progress-note">{{ t("ui.affection.maxTier") }}</p>
                  </div>
                </header>
                <div
                  :key="section"
                  class="entries-scroll"
                  :class="{ 'readings-scroll': section === 'affection' }"
                >
                  <p
                    v-if="enabled && negativeSummary.length"
                    class="mood-note flex items-start gap-2"
                    :aria-label="t('ui.affection.negativeTitle')"
                  >
                    <CloudRain :size="15" class="mt-0.5 shrink-0" />
                    <span class="flex flex-wrap gap-x-2">
                      <span v-for="item in negativeSummary" :key="item.key"
                        >{{ t("ui.affection.neg." + item.key) }} {{ item.value }}</span
                      >
                    </span>
                  </p>
                  <JournalStories
                    v-if="section === 'stories'"
                    :role="role"
                    @close="close"
                    @characters="goToCharacters"
                  />
                  <template v-else>
                    <template v-if="affection">
                      <div
                        v-if="negative"
                        class="sheet-tabs flex gap-5"
                        role="tablist"
                        :aria-label="t('ui.affection.title')"
                      >
                        <button
                          v-for="tab in tabs"
                          :id="titleId + '-' + tab"
                          :key="tab"
                          type="button"
                          role="tab"
                          :aria-controls="titleId + '-entries'"
                          :aria-selected="activeTab === tab"
                          :tabindex="activeTab === tab ? 0 : -1"
                          @click="activeTab = tab"
                          @keydown.left.prevent="focusTab(otherTab)"
                          @keydown.right.prevent="focusTab(otherTab)"
                          @keydown.home.prevent="focusTab('positive')"
                          @keydown.end.prevent="focusTab('negative')"
                        >
                          {{
                            t(
                              "ui.affection." +
                                (tab === "positive" ? "dimensionsTitle" : "feelingsTitle"),
                            )
                          }}
                        </button>
                      </div>
                      <h3 v-else class="sheet-tabs single-title">
                        {{ t("ui.affection.dimensionsTitle") }}
                      </h3>
                      <div
                        :id="titleId + '-entries'"
                        :role="negative ? 'tabpanel' : undefined"
                        :aria-labelledby="negative ? titleId + '-' + activeTab : undefined"
                        :tabindex="negative ? 0 : undefined"
                      >
                        <dl
                          class="reading-list"
                          :class="{ 'feelings-list': activeTab === 'negative' }"
                        >
                          <div v-for="row in readings" :key="row.key" class="reading">
                            <dt>
                              <span class="reading-name">{{ row.label }}</span>
                              <span class="reading-description">{{ row.description }}</span>
                            </dt>
                            <dd
                              class="reading-value"
                              :class="{ below: row.value < 0, overflow: row.value > 100 }"
                            >
                              <span aria-hidden="true" class="reading-track"
                                ><i
                                  :style="{ width: Math.min(100, Math.max(0, row.value)) + '%' }"
                                ></i
                              ></span>
                              <span class="tabular-nums">{{ Math.round(row.value) }}</span>
                            </dd>
                          </div>
                        </dl>
                      </div>
                      <section v-if="recentChange" class="change-note">
                        <h3 class="flex items-center gap-2 font-semibold">
                          <PencilLine :size="14" />{{ t("ui.affection.recentChange") }}
                        </h3>
                        <div
                          v-if="recentChange.entries.length"
                          class="mt-1 flex flex-wrap gap-x-4 gap-y-1"
                        >
                          <span v-for="entry in recentChange.entries" :key="entry.key">
                            {{ t("ui.affection." + entry.key) }}
                            <b
                              class="tabular-nums"
                              :class="entry.improved ? 'change-up' : 'change-down'"
                            >
                              {{ entry.delta > 0 ? "+" : "" }}{{ entry.delta }}
                            </b>
                          </span>
                        </div>
                        <p v-if="recentChange.reason" class="mt-1 break-words">
                          {{ recentChange.reason }}
                        </p>
                      </section>
                    </template>
                    <p v-else class="empty-entry">{{ t("ui.affection.noData") }}</p>

                    <details class="journal-help">
                      <summary class="flex cursor-pointer list-none items-center gap-2">
                        <Info :size="14" />{{ t("ui.affection.introTitle")
                        }}<ChevronDown :size="14" class="help-chevron ml-auto" />
                      </summary>
                      <div class="mt-2 space-y-1">
                        <p>{{ t("ui.affection.introEval") }}</p>
                        <p>{{ t("ui.affection.introPersist") }}</p>
                        <p>{{ t("ui.affection.introOverflow") }}</p>
                        <p>{{ t("ui.affection.introNegative") }}</p>
                      </div>
                    </details>
                  </template>
                </div>
              </section>
            </template>
          </PhotoDetailLayout>
          <nav
            v-if="showDetails"
            class="journal-sections"
            :aria-label="t('ui.affection.journalTitle')"
          >
            <button
              v-for="item in sections"
              :key="item.key"
              type="button"
              :aria-pressed="section === item.key"
              @click="section = item.key"
            >
              {{ item.label }}
            </button>
            <button
              v-if="section === 'achievements'"
              type="button"
              class="photo-action close-journal"
              @click="close"
            >
              {{ t("common.close") }}
            </button>
          </nav>
        </div>
      </Transition>
    </dialog>
  </Teleport>
</template>

<script setup lang="ts">
import {
  computed,
  defineAsyncComponent,
  nextTick,
  onBeforeUnmount,
  onDeactivated,
  onMounted,
  ref,
  useId,
  watch,
} from "vue";
import { BookHeart, ChevronDown, ChevronRight, CloudRain, Info, PencilLine } from "@lucide/vue";
import { listen } from "@tauri-apps/api/event";
import { getEnvConfigByKey } from "@/api/services/config";
import { backgroundImageUrl } from "@/utils/backgroundImageUrl";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import Button from "../base/widget/Button.vue";
import HeartLiquid from "./HeartLiquid.vue";
import PhotoDetailLayout from "@/components/ui/PhotoDetailLayout.vue";
import { useAppearanceStore } from "@/stores/modules/appearance";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useSettingsStore } from "@/stores/modules/settings";
import { avatarFolderParams } from "@/composables/role/useRoleAvatar";
import { getAvatarFile } from "@/api/services/character";
import { getAffection } from "@/api/services/affection";
import type { AffectionVector, NegativeVector } from "@/stores/modules/game/state";

const props = withDefaults(defineProps<{ entry?: "toolbar" | "stories" }>(), { entry: "toolbar" });
const JournalStories = defineAsyncComponent(() => import("./JournalStories.vue"));
const SettingsAchievement = defineAsyncComponent(
  () => import("@/components/settings/pages/SettingsAchievement.vue"),
);
const { t } = useI18n();
const gameStore = useGameStore();
const uiStore = useUIStore();
const settingsStore = useSettingsStore();
const appearance = useAppearanceStore();

const journal = ref<HTMLDialogElement | null>(null);
const titleId = useId();
const open = ref(false);
const visible = ref(false);
const showDetails = ref(true);
const enabled = ref(true);
type Section = "affection" | "stories" | "achievements";
const section = ref<Section>("affection");
const sections = computed(() => [
  ...(enabled.value ? [{ key: "affection" as const, label: t("ui.affection.title") }] : []),
  { key: "stories" as const, label: t("nav.adventure") },
  { key: "achievements" as const, label: t("nav.achievement") },
]);
const sceneImage = computed(() =>
  open.value ? backgroundImageUrl(uiStore.currentBackground) : "",
);
const avatarUrl = ref("");
const tabs = ["positive", "negative"] as const;
type Tab = (typeof tabs)[number];
const activeTab = ref<Tab>("positive");
const otherTab = computed(() => (activeTab.value === "positive" ? "negative" : "positive"));

const role = computed(() => gameStore.currentInteractRole ?? gameStore.mainRole);
const affection = computed(() => role.value?.affection);
const negative = computed(() => role.value?.negative);
const dimensions = [
  "fondness",
  "trust",
  "intimacy",
  "rapport",
  "interest",
  "longing",
] as const satisfies readonly (keyof AffectionVector)[];
const feelings = [
  "anger",
  "hurt",
  "disappointment",
  "indifference",
  "jealousy",
  "estrangement",
] as const satisfies readonly (keyof NegativeVector)[];
const average = computed(() => {
  const values = affection.value;
  return values
    ? Math.round(dimensions.reduce((sum, key) => sum + values[key], 0) / dimensions.length)
    : null;
});
const negativePeak = computed(() =>
  negative.value ? Math.max(...Object.values(negative.value)) : 0,
);
const negativeSummary = computed(() =>
  feelings
    .map((key) => ({ key, value: negative.value?.[key] ?? 0 }))
    .filter((item) => item.value > 30),
);
const heartbeatStyle = computed(() => ({
  "--heartbeat-duration":
    (average.value === null ? 1.8 : Math.min(2.2, Math.max(0.7, 1.9 - average.value / 125))) + "s",
}));

const tiers = [
  { key: "overflow", floor: 101 },
  { key: "blazing", floor: 81 },
  { key: "deep", floor: 61 },
  { key: "familiar", floor: 41 },
  { key: "plain", floor: 21 },
  { key: "acquainted", floor: 0 },
  { key: "estranged", floor: -Infinity },
] as const;
const tier = computed(() => {
  const score = average.value;
  if (score === null) return null;
  return tiers.find((stage) => score >= stage.floor) ?? null;
});
const nextTier = computed(() => {
  const stage = tier.value;
  const score = average.value;
  if (!stage || score === null) return null;
  const next = tiers[tiers.indexOf(stage) - 1];
  if (!next) return null;
  const start = Number.isFinite(stage.floor) ? stage.floor : score;
  return {
    key: next.key,
    points: next.floor - score,
    progress: (100 * (score - start)) / (next.floor - start),
  };
});

const readings = computed(() => {
  const n = negative.value;
  if (activeTab.value === "negative" && n)
    return feelings.map((key) => ({
      key,
      value: n[key],
      label: t("ui.affection.neg." + key),
      description: t("ui.affection.negDesc." + key),
    }));
  const a = affection.value;
  return a
    ? dimensions.map((key) => ({
        key,
        value: a[key],
        label: t("ui.affection." + key),
        description: t("ui.affection.dimDesc." + key),
      }))
    : [];
});

const recentChange = computed(() => {
  const change = gameStore.lastAffectionChange;
  if (!change || change.roleId !== role.value?.roleId) return null;
  const entries = [
    ...dimensions.map((key) => ({
      key,
      delta: change.deltas[key],
      improved: change.deltas[key] > 0,
    })),
    ...feelings.map((key) => ({
      key: "neg." + key,
      delta: change.negativeDeltas[key],
      improved: change.negativeDeltas[key] < 0,
    })),
  ].filter((entry) => Number.isFinite(entry.delta) && entry.delta !== 0);
  return entries.length || change.reason ? { entries, reason: change.reason } : null;
});

function focusTab(tab: Tab) {
  activeTab.value = tab;
  document.getElementById(titleId + "-" + tab)?.focus();
}

async function openJournal() {
  showDetails.value = true;
  section.value = props.entry === "stories" || !enabled.value ? "stories" : "affection";
  activeTab.value = "positive";
  open.value = true;
  visible.value = true;
  await nextTick();
  if (visible.value && !journal.value?.open) journal.value?.showModal();
}
function close() {
  visible.value = false;
}
function finishClose() {
  if (!visible.value) journal.value?.close();
}
function onClosed() {
  if (journal.value?.open) return;
  visible.value = false;
  open.value = false;
}
function goToCharacters() {
  close();
  uiStore.setSettingsTab("character");
  uiStore.toggleSettings(true);
}
watch(
  () => uiStore.showSettings,
  (show) => {
    if (props.entry === "toolbar" ? show : !show) close();
  },
);
onDeactivated(() => journal.value?.close());

let disposed = false;
let unlisten: (() => void) | undefined;
onMounted(async () => {
  let changed = false;
  const stop = await listen<boolean>("affection:enabled-changed", ({ payload }) => {
    changed = true;
    enabled.value = payload !== false;
  });
  if (disposed) {
    stop();
    return;
  }
  unlisten = stop;
  try {
    const item = await getEnvConfigByKey("affection.enabled");
    if (!disposed && !changed) enabled.value = item.value !== "false";
  } catch {
    /* 配置不可用时使用默认值。 */
  }
});
onBeforeUnmount(() => {
  disposed = true;
  unlisten?.();
  journal.value?.close();
});
watch(enabled, (value) => {
  if (!value && props.entry === "toolbar") close();
  if (!value && section.value === "affection") section.value = "stories";
});
watch(
  () => role.value?.roleId,
  () => {
    activeTab.value = "positive";
  },
);
watch(negative, (value) => {
  if (!value) activeTab.value = "positive";
});

watch(
  () =>
    [
      open.value,
      role.value?.roleId,
      role.value?.character_folder,
      role.value?.clothesName,
    ] as const,
  async ([visible], _, onCleanup) => {
    avatarUrl.value = "";
    const current = role.value;
    if (!visible || !current) return;
    let active = true;
    onCleanup(() => {
      active = false;
    });
    try {
      const { characterFolder, clothesName } = avatarFolderParams(current);
      const path = await getAvatarFile(characterFolder, clothesName, "正常").catch(() =>
        getAvatarFile(characterFolder, clothesName),
      );
      if (active) avatarUrl.value = convertFileSrc(path);
    } catch {
      /* 缺少头像时照片框显示角色首字。 */
    }
  },
);

// 设置页可以修改初始值；打开时刷新，保留请求期间收到的实时变化。
watch(
  () => open.value && enabled.value,
  async (shouldRefresh, _, onCleanup) => {
    if (!shouldRefresh) return;
    let active = true;
    onCleanup(() => {
      active = false;
    });
    const snapshot = Object.values(gameStore.gameRoles).map((r) => ({
      role: r,
      previous: r.affection,
    }));
    try {
      const values = await getAffection();
      if (!active) return;
      for (const { role: r, previous } of snapshot) {
        const fresh = values[r.roleId];
        if (fresh && r === gameStore.gameRoles[r.roleId] && r.affection === previous) {
          r.affection = fresh;
          r.negative = fresh.negative;
        }
      }
    } catch (error) {
      console.warn("[Affection] 刷新好感度失败", error);
    }
  },
);
</script>

<style scoped>
.affection-journal {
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
.affection-journal::backdrop {
  background: transparent;
}
.affection-journal[data-mode="dark"] {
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
  position: relative;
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
.score-block {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: baseline;
  gap: 0.25rem 0.6rem;
}
.score-label,
.progress-note,
.mood-note {
  font-size: max(12px, 0.8125rem);
  line-height: 1.5;
  color: var(--muted);
}
.score-line {
  justify-content: flex-end;
  margin-inline-start: auto;
}
.score {
  font-size: 1.45rem;
  font-weight: 600;
  line-height: 1.15;
}
.tier-name {
  color: var(--rose);
  font-size: 0.875rem;
  font-weight: 600;
}
.tier-name.troubled,
.mood-note {
  color: var(--troubled);
}
.tier-track,
.progress-note {
  flex-basis: 100%;
}
.tier-track {
  height: 2px;
  margin-top: 2px;
  background: var(--track);
}
.tier-track > div {
  background: var(--binding);
}
.progress-note {
  text-align: end;
  font-size: max(11px, 0.75rem);
}
.mood-note {
  margin-bottom: 0.75rem;
}
.entries-scroll {
  min-height: 0;
  flex: 1;
  overflow: auto;
  overscroll-behavior: contain;
  margin-top: clamp(0.5rem, 2.2vh, 1.4rem);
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
  left: 57%;
  right: max(5%, var(--safe-area-inset-right));
  top: calc(88% + 0.4rem);
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 1.4rem;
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
.journal-sections button[aria-pressed],
.sheet-tabs button {
  border-bottom: 2px solid transparent;
  padding: 0.25rem 0;
  color: var(--muted);
  font-size: max(13px, 0.875rem);
  font-weight: 550;
}
.journal-sections button[aria-pressed="true"],
.sheet-tabs button[aria-selected="true"] {
  border-color: currentColor;
  color: var(--ink);
}
.collection-open {
  flex-direction: column;
  gap: 0.4rem;
}
.collection-open .journal-sections {
  position: static;
  justify-content: center;
}
.sheet-tabs {
  display: flex;
  align-items: center;
  margin-bottom: 0.5rem;
}
.sheet-tabs button[aria-selected="true"] {
  color: var(--rose);
}
.single-title {
  font-weight: 600;
  color: var(--ink);
}
.reading {
  min-height: clamp(46px, 7.4vh, 68px);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 0.5rem 0;
}
.reading-name,
.reading-description {
  display: block;
}
.reading-name {
  color: var(--muted);
  font-size: max(12px, 0.8125rem);
  font-weight: 600;
}
.reading-description {
  margin-top: 0.15rem;
  font-size: max(14px, 1rem);
  line-height: 1.55;
}
.reading-value {
  display: flex;
  align-items: center;
  gap: 0.65rem;
  color: var(--rose);
  font-size: 1.1rem;
  font-weight: 600;
}
.reading-value > span:last-child {
  min-width: 2.5ch;
  text-align: end;
}
.reading-track {
  width: clamp(26px, 4vw, 64px);
  height: 2px;
  background: var(--track);
}
.reading-track i {
  display: block;
  height: 100%;
  background: currentColor;
  opacity: 0.75;
  transition: width 0.25s ease;
}
.feelings-list .reading-value,
.reading-value.below {
  color: var(--cool);
}
.reading-value.overflow {
  font-weight: 800;
}
.journal-fade-enter-active,
.journal-fade-leave-active {
  transition: opacity 0.3s ease;
}
.journal-fade-enter-from,
.journal-fade-leave-to {
  opacity: 0;
}
.change-note {
  border-left: 2px solid var(--binding);
  margin-top: 17px;
  padding-left: 12px;
  font-size: 13px;
  line-height: 1.55;
}
.change-up {
  color: var(--improved);
}
.change-down {
  color: var(--rose);
}
.journal-help {
  color: var(--muted);
  margin-top: 11px;
  font-size: 13px;
  line-height: 1.55;
}
.journal-help summary {
  min-height: 30px;
}
.journal-help summary:hover {
  color: var(--ink);
}
.journal-help[open] .help-chevron {
  transform: rotate(180deg);
}
.empty-entry {
  padding: 44px 0;
  color: var(--muted);
  font-size: 15px;
}
.affection-journal :focus-visible {
  outline: 2px solid var(--binding);
  outline-offset: 2px;
}
.heartbeat {
  transform-origin: center;
  animation: heartbeat var(--heartbeat-duration, 1.8s) ease-in-out infinite;
}
@keyframes heartbeat {
  0%,
  28%,
  60%,
  100% {
    transform: scale(1);
  }
  14% {
    transform: scale(1.22);
  }
  42% {
    transform: scale(1.12);
  }
}

@media (width < 48rem) and (orientation: portrait) {
  .journal-stage.has-details {
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    gap: 0.6rem;
    padding: max(0.8rem, var(--safe-area-inset-top)) max(1rem, var(--safe-area-inset-right))
      max(0.65rem, var(--safe-area-inset-bottom)) max(1rem, var(--safe-area-inset-left));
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
  .entries-scroll {
    margin-top: 0.25rem;
  }
  .journal-sections {
    position: static;
    justify-content: center;
    flex: none;
  }
}
@media (width < 48rem) and (orientation: landscape) {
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
</style>
