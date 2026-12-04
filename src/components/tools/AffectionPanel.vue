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
      :data-book-backdrop="visible && !fullscreen"
      :aria-label="t('ui.affection.journalTitle')"
      class="affection-journal fixed inset-0 m-0 border-0 p-0"
      @cancel.self.prevent="cancelJournal"
      @close="onClosed"
      @keydown.esc.prevent.stop="!$event.repeat && cancelJournal()"
      @keydown.stop
      @touchstart.stop
      @touchend.stop
    >
      <Transition name="journal-fade" @after-leave="finishClose">
        <div v-if="visible" class="journal-shell">
          <Transition
            name="journal-mode"
            @before-enter="activateView"
            @before-leave="deactivateView"
          >
            <component
              :is="fullscreen ? FullscreenAffectionJournal : CompactAffectionJournal"
              :key="fullscreen ? 'fullscreen' : 'compact'"
              v-bind="viewProps"
              :dark="appearance.affectionDarkMode"
              :role="role"
              @close="close"
              @toggle-size="toggleSize"
              @image-error="onImageError"
            >
              <template #score>
                <div v-if="enabled && tier && average !== null" class="score-block">
                  <p class="score-label">{{ t("ui.affection.average") }}</p>
                  <div class="score-line flex flex-wrap items-baseline gap-x-3">
                    <strong class="score journal-type tabular-nums">{{ average }}</strong>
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
                    <div
                      class="tier-track mt-2 h-[3px] overflow-hidden rounded-full"
                      aria-hidden="true"
                    >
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
              </template>
              <template #mood>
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
              </template>
              <template #readings="{ panelId }">
                <template v-if="affection">
                  <div
                    v-if="negative"
                    class="sheet-tabs flex gap-5"
                    role="tablist"
                    :aria-label="t('ui.affection.title')"
                  >
                    <button
                      v-for="tab in tabs"
                      :id="panelId + '-' + tab"
                      :key="tab"
                      type="button"
                      role="tab"
                      :aria-controls="panelId + '-entries'"
                      :aria-selected="activeTab === tab"
                      :tabindex="activeTab === tab ? 0 : -1"
                      @click="activeTab = tab"
                      @keydown.left.prevent="focusTab(otherTab, panelId)"
                      @keydown.right.prevent="focusTab(otherTab, panelId)"
                      @keydown.home.prevent="focusTab('positive', panelId)"
                      @keydown.end.prevent="focusTab('negative', panelId)"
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
                    :id="panelId + '-entries'"
                    :role="negative ? 'tabpanel' : undefined"
                    :aria-labelledby="negative ? panelId + '-' + activeTab : undefined"
                    :tabindex="negative ? 0 : undefined"
                  >
                    <dl class="reading-list" :class="{ 'feelings-list': activeTab === 'negative' }">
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
                            ><i :style="{ width: Math.min(100, Math.max(0, row.value)) + '%' }"></i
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
            </component>
          </Transition>
        </div>
      </Transition>
    </dialog>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onDeactivated, onMounted, ref, watch } from "vue";
import { BookHeart, ChevronDown, ChevronRight, CloudRain, Info, PencilLine } from "@lucide/vue";
import { listen } from "@tauri-apps/api/event";
import { getEnvConfigByKey } from "@/api/services/config";
import { backgroundImageUrl } from "@/utils/backgroundImageUrl";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import Button from "../base/widget/Button.vue";
import HeartLiquid from "./HeartLiquid.vue";
import CompactAffectionJournal from "./CompactAffectionJournal.vue";
import FullscreenAffectionJournal, { type JournalSection } from "./FullscreenAffectionJournal.vue";
import { useAppearanceStore } from "@/stores/modules/appearance";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useSettingsStore } from "@/stores/modules/settings";
import { avatarFolderParams } from "@/composables/role/useRoleAvatar";
import { getAvatarFile } from "@/api/services/character";
import { getAffection } from "@/api/services/affection";
import type { AffectionVector, NegativeVector } from "@/stores/modules/game/state";

const props = withDefaults(defineProps<{ entry?: "toolbar" | "stories" }>(), { entry: "toolbar" });
const { t } = useI18n();
const gameStore = useGameStore();
const uiStore = useUIStore();
const settingsStore = useSettingsStore();
const appearance = useAppearanceStore();

const journal = ref<HTMLDialogElement | null>(null);
const open = ref(false);
const visible = ref(false);
const enabled = ref(true);
const fullscreen = ref(false);
const expandedFromCompact = ref(false);
const initialSection = ref<JournalSection>("affection");
const avatarUrl = ref("");
const portraitImage = ref<{ src: string; standing: boolean }>();
const tabs = ["positive", "negative"] as const;
type Tab = (typeof tabs)[number];
const activeTab = ref<Tab>("positive");
const otherTab = computed(() => (activeTab.value === "positive" ? "negative" : "positive"));

const role = computed(() => gameStore.currentInteractRole ?? gameStore.mainRole);
const viewProps = computed(() =>
  fullscreen.value
    ? {
        portraitImage: portraitImage.value,
        sceneImage: backgroundImageUrl(uiStore.currentBackground),
        sceneName: gameStore.currentScene?.scene_name,
        enabled: enabled.value,
        initialSection: initialSection.value,
      }
    : { avatarUrl: avatarUrl.value },
);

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

function focusTab(tab: Tab, panelId: string) {
  activeTab.value = tab;
  document.getElementById(panelId + "-" + tab)?.focus();
}

async function openJournal() {
  fullscreen.value = props.entry === "stories";
  initialSection.value = props.entry === "stories" ? "stories" : "affection";
  expandedFromCompact.value = false;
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
function activateView(el: Element) {
  (el as HTMLElement).inert = false;
}
function deactivateView(el: Element) {
  (el as HTMLElement).inert = true;
}
async function toggleSize(target: JournalSection = "affection") {
  if (!enabled.value || !visible.value) return;
  if (!fullscreen.value) initialSection.value = target;
  fullscreen.value = !fullscreen.value;
  expandedFromCompact.value = fullscreen.value;
  await nextTick();
  if (!visible.value) return;
  const view = journal.value?.querySelector(".journal-view:not([inert])");
  const selector =
    initialSection.value === "affection"
      ? ".journal-size-toggle"
      : fullscreen.value
        ? ".journal-sections [aria-pressed='true']"
        : `[data-journal-section="${initialSection.value}"]`;
  view?.querySelector<HTMLButtonElement>(selector)?.focus({ preventScroll: true });
}
function cancelJournal() {
  if (fullscreen.value && expandedFromCompact.value && enabled.value) void toggleSize();
  else close();
}
function onImageError(src: string) {
  if (avatarUrl.value === src) avatarUrl.value = "";
  if (portraitImage.value?.src === src) {
    portraitImage.value = avatarUrl.value ? { src: avatarUrl.value, standing: false } : undefined;
  }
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
  if (!value && props.entry === "stories" && visible.value && !fullscreen.value) {
    expandedFromCompact.value = false;
    initialSection.value = "stories";
    fullscreen.value = true;
  }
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
    portraitImage.value = undefined;
    const current = role.value;
    if (!visible || !current) return;
    let active = true;
    onCleanup(() => {
      active = false;
    });
    const { characterFolder, clothesName } = avatarFolderParams(current);
    const [avatar, standing] = await Promise.allSettled([
      getAvatarFile(characterFolder, clothesName),
      getAvatarFile(characterFolder, clothesName, "正常"),
    ]);
    if (!active) return;
    if (avatar.status === "fulfilled") avatarUrl.value = convertFileSrc(avatar.value);
    if (standing.status === "fulfilled") {
      portraitImage.value = { src: convertFileSrc(standing.value), standing: true };
    } else if (avatarUrl.value) {
      portraitImage.value = { src: avatarUrl.value, standing: false };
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
  width: 100%;
  height: 100%;
  max-width: none;
  max-height: none;
  overflow: hidden;
  background: transparent;
}
.affection-journal::backdrop {
  background: rgb(16 23 31 / 0%);
  backdrop-filter: blur(0);
  transition:
    background-color 0.28s ease,
    backdrop-filter 0.28s ease;
}
.affection-journal[data-book-backdrop="true"]::backdrop {
  background: rgb(16 23 31 / 49%);
  backdrop-filter: blur(4px);
}
@starting-style {
  .affection-journal[data-book-backdrop="true"]::backdrop {
    background: rgb(16 23 31 / 0%);
    backdrop-filter: blur(0);
  }
}
.journal-shell {
  position: relative;
  isolation: isolate;
  width: 100%;
  height: 100%;
  overflow: hidden;
}
.journal-fade-enter-active,
.journal-fade-leave-active {
  transition: opacity 0.3s ease;
}
.journal-mode-enter-active,
.journal-mode-leave-active {
  transition: opacity 0.28s ease-in-out;
}
.journal-mode-enter-active {
  z-index: 1;
}
.journal-mode-leave-active {
  pointer-events: none;
}
.journal-fade-enter-from,
.journal-fade-leave-to,
.journal-mode-enter-from,
.journal-mode-leave-to {
  opacity: 0;
}
.journal-mode-enter-active :deep(.spread),
.journal-mode-leave-active :deep(.spread),
.journal-mode-enter-active :deep(.entries-page),
.journal-mode-leave-active :deep(.entries-page) {
  transition: transform 0.28s ease-out;
}
.journal-mode-enter-from :deep(.spread),
.journal-mode-leave-to :deep(.spread) {
  transform: scale(0.96);
}
.journal-stage.journal-mode-enter-from :deep(.entries-page),
.journal-stage.journal-mode-leave-to :deep(.entries-page) {
  transform: translateX(8px);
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

@media (prefers-reduced-motion: reduce) {
  .affection-journal::backdrop,
  .journal-shell,
  .journal-shell :deep(*),
  .heartbeat {
    animation: none !important;
    transition: none !important;
  }
}
</style>
