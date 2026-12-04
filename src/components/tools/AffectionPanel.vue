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
        <div v-if="visible" class="journal-stage" @click.self="close">
          <img v-if="sceneImage" class="journal-ambient" :src="sceneImage" alt="" />
          <header class="journal-header">
            <h2 :id="titleId" class="flex items-center gap-2 font-semibold tracking-wide">
              <BookHeart :size="19" :stroke-width="1.6" />{{ t("ui.affection.journalTitle") }}
            </h2>
            <nav class="journal-sections" :aria-label="t('ui.affection.journalTitle')">
              <button
                v-for="item in sections"
                :key="item.key"
                type="button"
                :aria-pressed="section === item.key"
                @click="section = item.key"
              >
                {{ item.label }}
              </button>
            </nav>
            <button
              type="button"
              autofocus
              class="close-journal grid size-9 place-items-center rounded-full"
              :aria-label="t('common.close')"
              @click="close"
            >
              <X :size="20" />
            </button>
          </header>
          <SettingsAchievement v-if="section === 'achievements'" embedded class="min-h-0" />
          <div v-else class="journal-pages" :class="{ 'story-spread': section === 'stories' }">
            <section class="profile-page">
              <div class="profile-content">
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
                    <span v-else aria-hidden="true" class="portrait-initial journal-type text-5xl">
                      {{ Array.from(role?.roleName || "")[0] || "♡" }}
                    </span>
                  </div>
                  <figcaption v-if="role && section === 'stories'">
                    <strong class="journal-type">{{ role.roleName }}</strong>
                    <span v-if="role.roleSubTitle">{{ role.roleSubTitle }}</span>
                  </figcaption>
                </figure>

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
              </div>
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
            </section>

            <JournalStories
              v-if="section === 'stories'"
              class="entries-page"
              :role="role"
              @close="close"
              @characters="goToCharacters"
            />
            <section v-else class="entries-page">
              <h3 class="entry-heading journal-type">
                {{ role?.roleName || t("ui.affection.title") }}
              </h3>
              <p
                v-if="role?.roleSubTitle || gameStore.currentScene?.scene_name"
                class="mb-4 text-sm text-(--muted)"
              >
                {{
                  [role?.roleSubTitle, gameStore.currentScene?.scene_name]
                    .filter(Boolean)
                    .join(" · ")
                }}
              </p>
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
                      <b class="tabular-nums" :class="entry.improved ? 'change-up' : 'change-down'">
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
            </section>
          </div>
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
import { BookHeart, ChevronDown, ChevronRight, CloudRain, Info, PencilLine, X } from "@lucide/vue";
import { listen } from "@tauri-apps/api/event";
import { getEnvConfigByKey } from "@/api/services/config";
import { backgroundImageUrl } from "@/utils/backgroundImageUrl";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import Button from "../base/widget/Button.vue";
import HeartLiquid from "./HeartLiquid.vue";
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
  --ink: #303b41;
  --muted: #515f64;
  --rose: #91485e;
  --binding: #537777;
  --rule: #90978e65;
  --track: #89968e47;
  --cool: #3b6573;
  --improved: #426854;
  --troubled: #815664;
  --wash: linear-gradient(100deg, #232d3982, #e9e8dded 53%, #f7f3e9f5 100%);
  --panel: #fffaf08c;
  --node-paper: #f7f4ec;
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
  --ink: #f2ece8;
  --muted: #c5c5cb;
  --rose: #eca9be;
  --binding: #9ebebc;
  --rule: #c5c2bc40;
  --track: #b6bab53b;
  --cool: #a6d2de;
  --improved: #a4d4bc;
  --troubled: #e7abbf;
  --wash: linear-gradient(100deg, #09101c9c, #212534df 55%, #151b26ec);
  --panel: #ded9cc10;
  --node-paper: #2b303a;
}
.journal-stage {
  isolation: isolate;
  overflow: hidden;
  height: 100%;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  position: relative;
  padding: max(18px, var(--safe-area-inset-top)) max(4vw, var(--safe-area-inset-right))
    max(22px, var(--safe-area-inset-bottom)) max(4vw, var(--safe-area-inset-left));
  backdrop-filter: blur(24px) saturate(0.8);
}
.journal-ambient {
  position: absolute;
  inset: -32px;
  z-index: -2;
  width: calc(100% + 64px);
  height: calc(100% + 64px);
  max-width: none;
  object-fit: cover;
  filter: blur(24px) saturate(0.8);
  pointer-events: none;
}
.journal-stage::before {
  content: "";
  position: absolute;
  inset: 0;
  z-index: -1;
  background: var(--wash);
  pointer-events: none;
}
.journal-header {
  width: min(100%, 1320px);
  margin-inline: auto;
  display: grid;
  grid-template-columns: 1fr auto auto;
  align-items: center;
  gap: clamp(14px, 3vw, 46px);
  padding-bottom: 12px;
  border-bottom: 1px solid var(--rule);
}
.journal-header h2 {
  font-size: 16px;
  color: #fff;
  text-shadow: 0 1px 6px #162531a6;
}
.journal-sections {
  display: flex;
  align-items: center;
  gap: clamp(14px, 2.2vw, 32px);
}
.journal-sections button {
  position: relative;
  padding: 8px 0;
  color: var(--muted);
  font-weight: 600;
}
.journal-sections button[aria-pressed="true"] {
  color: var(--rose);
}
.journal-sections button[aria-pressed="true"]::after {
  content: "";
  position: absolute;
  height: 2px;
  inset: auto 0 -1px;
  background: currentColor;
}
.close-journal {
  color: var(--muted);
  border: 1px solid var(--rule);
}
.close-journal:hover {
  color: var(--ink);
  background: var(--panel);
}
.journal-pages {
  min-height: 0;
  width: min(100%, 1220px);
  margin: 0 auto;
  display: grid;
  grid-template-columns: minmax(0, 0.86fr) minmax(0, 1.14fr);
  align-items: center;
  gap: clamp(34px, 7vw, 120px);
  padding-block: clamp(12px, 3vh, 40px);
}
.story-spread {
  grid-template-columns: minmax(0, 0.7fr) minmax(0, 1.3fr);
}
.journal-type {
  font-family: var(--font-app), Georgia, "Songti SC", SimSun, serif;
}
.profile-page {
  min-width: 0;
  min-height: 0;
  max-height: 100%;
  overflow: auto;
  padding: 14px 18px;
  scrollbar-width: thin;
}
.profile-content {
  width: min(100%, 46dvh, 400px);
  margin: auto;
}
.portrait {
  position: relative;
  width: 100%;
  height: clamp(180px, 60dvh, 660px);
  transform: rotate(-3deg);
  overflow: hidden;
  border-radius: 8px;
  background: #78868b;
  box-shadow: 0 12px 36px #10162155;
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
.portrait-scene {
  object-fit: cover;
}
.portrait-role {
  object-fit: cover;
  object-position: center top;
}
.portrait-initial {
  z-index: 1;
  color: white;
}
.portrait figcaption {
  position: absolute;
  inset: auto 0 0;
  display: grid;
  padding: 42px 20px 16px;
  background: linear-gradient(transparent, #0e182cd9);
  color: #fff;
}
.portrait figcaption strong {
  font-size: clamp(22px, 2.6vw, 38px);
  line-height: 1.25;
}
.portrait figcaption span {
  font-size: 13px;
  opacity: 0.84;
}
.score-block,
.mood-note {
  width: min(100%, 370px);
  margin: 20px auto 0;
  padding: 12px 16px;
  border-radius: 4px;
  background: var(--node-paper);
  box-shadow: 0 2px 6px #15212819;
}
.score-block {
  display: grid;
  grid-template-columns: 1fr auto;
  align-items: baseline;
  gap: 3px 12px;
}
.tier-track,
.progress-note {
  grid-column: 1 / -1;
}
.score-label,
.progress-note,
.mood-note {
  font-size: 13px;
  color: var(--muted);
}
.score {
  font-size: 30px;
  font-weight: 500;
  line-height: 1;
}
.tier-name {
  color: var(--rose);
  font-weight: 650;
}
.tier-name.troubled,
.mood-note {
  color: var(--troubled);
}
.tier-track {
  background: var(--track);
}
.tier-track > div {
  background: var(--binding);
}
.progress-note {
  margin-top: 2px;
}
.mood-note {
  margin-top: 6px;
}
.entries-page {
  min-width: 0;
  min-height: 0;
  max-height: 100%;
  overflow: auto;
  padding: 8px 6px 12px;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  scrollbar-color: var(--binding) transparent;
}
.entry-heading {
  font-size: clamp(24px, 3.1vw, 42px);
  font-weight: 600;
  letter-spacing: 0.045em;
  margin-bottom: 1rem;
}
.journal-fade-enter-active,
.journal-fade-leave-active {
  transition: opacity 0.3s ease;
}
.journal-fade-enter-from,
.journal-fade-leave-to {
  opacity: 0;
}
.journal-fade-enter-active .portrait,
.journal-fade-leave-active .portrait,
.journal-fade-enter-active .entries-page,
.journal-fade-leave-active .entries-page {
  transition: transform 0.3s ease-out;
}
.journal-fade-enter-from .portrait,
.journal-fade-leave-to .portrait {
  transform: translateY(12px) rotate(-5deg);
}
.journal-fade-enter-from .entries-page,
.journal-fade-leave-to .entries-page {
  transform: translateX(12px);
}
.sheet-tabs {
  border-bottom: 1px solid var(--rule);
}
.sheet-tabs button,
.single-title {
  font-weight: 650;
  font-size: 16px;
  line-height: 1.4;
}
.sheet-tabs button {
  position: relative;
  padding: 3px 0 10px;
  color: var(--muted);
  cursor: pointer;
}
.sheet-tabs button[aria-selected="true"] {
  color: var(--rose);
}
.sheet-tabs button[aria-selected="true"]::after {
  content: "";
  position: absolute;
  bottom: -1px;
  left: 0;
  right: 0;
  height: 3px;
  background: var(--rose);
}
.single-title {
  padding-block: 3px 10px;
}
.reading {
  min-height: 54px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 8px 0;
  border-bottom: 1px solid var(--rule);
}
.reading-name,
.reading-description {
  display: block;
}
.reading-name {
  font-size: 15px;
  line-height: 1.4;
  font-weight: 650;
}
.reading-description {
  color: var(--muted);
  font-size: 12px;
  line-height: 1.45;
  margin-top: 2px;
}
.reading-value {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--rose);
  font-weight: 650;
  font-size: 18px;
}
.reading-value > span:last-child {
  min-width: 2.5ch;
  text-align: right;
}
.reading-track {
  width: clamp(35px, 5vw, 68px);
  height: 3px;
  background: var(--track);
}
.reading-track i {
  display: block;
  height: 100%;
  background: currentColor;
  opacity: 0.7;
  transition: width 0.25s ease;
}
.feelings-list .reading-value,
.reading-value.below {
  color: var(--cool);
}
.reading-value.overflow {
  font-weight: 800;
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

@media (max-width: 700px) {
  .journal-stage {
    padding-inline: max(14px, var(--safe-area-inset-left)) max(14px, var(--safe-area-inset-right));
  }
  .journal-header {
    gap: 10px;
  }
  .journal-header h2 {
    color: var(--ink);
    text-shadow: none;
  }
  .journal-sections {
    gap: 10px;
  }
  .journal-pages,
  .story-spread {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    overflow-y: auto;
  }
  .profile-page {
    flex: none;
    overflow: visible;
    padding: 8px;
  }
  .profile-content {
    width: 100%;
    display: grid;
    grid-template-columns: minmax(88px, 30%) 1fr;
    align-items: center;
    gap: 15px;
  }
  .portrait {
    height: clamp(100px, 18dvh, 145px);
  }
  .portrait figcaption {
    padding: 18px 8px 6px;
  }
  .portrait figcaption strong {
    font-size: 18px;
  }
  .portrait figcaption span {
    display: none;
  }
  .score-block,
  .mood-note {
    margin: 0;
  }
  .entries-page {
    overflow: visible;
    max-height: none;
    flex: none;
  }
  .entry-heading {
    margin-bottom: 8px;
  }
}
@media (prefers-reduced-motion: reduce) {
  .journal-stage,
  .journal-stage *,
  .heartbeat {
    animation: none !important;
    transition: none !important;
  }
}
</style>
