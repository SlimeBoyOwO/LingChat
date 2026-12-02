<template>
  <Button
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

  <Teleport to="body">
    <dialog
      ref="journal"
      :data-theme="appearance.affectionTheme"
      :data-mode="appearance.affectionDarkMode ? 'dark' : 'light'"
      :aria-labelledby="titleId"
      class="affection-journal fixed inset-0 m-auto border-0 p-0"
      @click.self="close"
      @cancel.prevent="close"
      @close="open = false"
      @keydown.stop
    >
      <div class="spread">
        <button
          type="button"
          autofocus
          class="close-journal absolute top-3 right-3 z-10 grid size-9 place-items-center rounded-full"
          :aria-label="t('common.close')"
          @click="close"
        >
          <X :size="18" />
        </button>
        <div class="journal-pages">
          <section class="profile-page">
            <h2 :id="titleId" class="journal-title flex items-center gap-2">
              <component :is="isRadar ? Radar : BookHeart" :size="18" :stroke-width="1.7" />
              {{ t(isRadar ? "ui.affection.title" : "ui.affection.journalTitle") }}
            </h2>
            <div class="profile-content">
              <figure v-if="role" class="portrait">
                <div class="portrait-image grid place-items-center overflow-hidden">
                  <img
                    v-if="avatarUrl"
                    :src="avatarUrl"
                    alt=""
                    class="size-full object-cover"
                    @error="avatarUrl = ''"
                  />
                  <span v-else aria-hidden="true" class="journal-type text-4xl">
                    {{ Array.from(role.roleName)[0] || "♡" }}
                  </span>
                </div>
                <figcaption class="journal-type">{{ role.roleName }}</figcaption>
              </figure>

              <div v-if="tier && average !== null" class="score-block">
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
              v-if="negativeSummary.length"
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

          <section class="entries-page">
            <template v-if="affection">
              <div v-if="isRadar" class="radar-pair">
                <AffectionRadar
                  :title="t('ui.affection.dimensionsTitle')"
                  :rows="positiveReadings"
                />
                <AffectionRadar
                  v-if="negative"
                  class="feelings-radar"
                  :title="t('ui.affection.feelingsTitle')"
                  :rows="negativeReadings"
                />
              </div>
              <template v-else>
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
              </template>
              <section v-if="recentChange" class="change-note">
                <h3 class="flex items-center gap-2 font-semibold">
                  <PencilLine :size="14" />{{ t("ui.affection.recentChange") }}
                </h3>
                <div v-if="recentChange.entries.length" class="mt-1 flex flex-wrap gap-x-4 gap-y-1">
                  <span v-for="entry in recentChange.entries" :key="entry.key">
                    {{ t("ui.affection." + entry.key) }}
                    <b class="tabular-nums" :class="entry.improved ? 'change-up' : 'change-down'">
                      {{ entry.delta > 0 ? "+" : "" }}{{ entry.delta }}
                    </b>
                  </span>
                </div>
                <p v-if="recentChange.reason" class="mt-1 break-words">{{ recentChange.reason }}</p>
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
    </dialog>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, ref, useId, watch } from "vue";
import { BookHeart, ChevronDown, CloudRain, Info, PencilLine, Radar, X } from "@lucide/vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import Button from "../base/widget/Button.vue";
import HeartLiquid from "./HeartLiquid.vue";
import AffectionRadar from "./AffectionRadar.vue";
import { useAppearanceStore } from "@/stores/modules/appearance";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useSettingsStore } from "@/stores/modules/settings";
import { avatarFolderParams } from "@/composables/role/useRoleAvatar";
import { getAvatarFile } from "@/api/services/character";
import { getAffection } from "@/api/services/affection";
import type { AffectionVector, NegativeVector } from "@/stores/modules/game/state";

const { t } = useI18n();
const gameStore = useGameStore();
const uiStore = useUIStore();
const settingsStore = useSettingsStore();
const appearance = useAppearanceStore();
const isRadar = computed(() => appearance.affectionTheme === "radar");

const journal = ref<HTMLDialogElement | null>(null);
const titleId = useId();
const open = ref(false);
const avatarUrl = ref("");
const tabs = ["positive", "negative"] as const;
type Tab = (typeof tabs)[number];
const activeTab = ref<Tab>("positive");
const otherTab = computed(() => (activeTab.value === "positive" ? "negative" : "positive"));

const role = computed(() => gameStore.currentInteractRole);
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

const negativeReadings = computed(() => {
  const n = negative.value;
  return n
    ? feelings.map((key) => ({
        key,
        value: n[key],
        label: t("ui.affection.neg." + key),
        description: t("ui.affection.negDesc." + key),
      }))
    : [];
});
const positiveReadings = computed(() => {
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

const readings = computed(() =>
  activeTab.value === "negative" && negative.value
    ? negativeReadings.value
    : positiveReadings.value,
);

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

function openJournal() {
  activeTab.value = "positive";
  journal.value?.showModal();
  open.value = true;
}
function close() {
  journal.value?.close();
}
watch(
  () => uiStore.showSettings,
  (show) => {
    if (show) close();
  },
);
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
      const path = await getAvatarFile(characterFolder, clothesName);
      if (active) avatarUrl.value = convertFileSrc(path);
    } catch {
      /* 缺少头像时照片框显示角色首字。 */
    }
  },
);

// 设置页可以修改初始值；打开时刷新，保留请求期间收到的实时变化。
watch(open, async (visible, _, onCleanup) => {
  if (!visible) return;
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
});
</script>

<style scoped>
.affection-journal {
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
.affection-journal::backdrop {
  background: rgb(16 23 31 / 49%);
  backdrop-filter: blur(4px);
}
.affection-journal[data-mode="dark"] {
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
.journal-type {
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
.score-block {
  width: 100%;
  max-width: 185px;
}
.score-label,
.progress-note,
.mood-note {
  color: var(--muted);
  font-size: 13px;
  line-height: 1.5;
}
.score {
  color: var(--ink);
  font-size: 52px;
  line-height: 1.04;
  font-weight: 500;
}
.tier-name {
  color: var(--rose);
  font-size: 16px;
  font-weight: 650;
}
.tier-name.troubled,
.mood-note {
  color: var(--troubled);
}
.tier-track {
  background: var(--rule);
}
.tier-track > div {
  background: var(--binding);
}
.progress-note {
  margin-top: 7px;
}
.mood-note {
  margin-top: 16px;
}
.entries-page {
  min-width: 0;
  padding: 22px 32px 17px;
  background: linear-gradient(to right, #5b4b320c, transparent 13px);
}
.close-journal {
  color: var(--muted);
  background: var(--paper);
  cursor: pointer;
}
.close-journal:hover,
.close-journal:focus-visible {
  background: color-mix(in srgb, var(--ink) 9%, var(--paper));
  color: var(--ink);
}
.sheet-tabs {
  padding-right: 25px;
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
.affection-journal[data-theme="radar"] .spread {
  border-radius: 14px;
  box-shadow: 0 12px 38px #10172255;
}
[data-theme="radar"] .journal-pages {
  display: block;
}
[data-theme="radar"] .profile-page {
  padding: 18px 24px 14px;
  border: 0;
  border-bottom: 1px solid var(--rule);
  background: var(--paper);
}
[data-theme="radar"] .profile-content {
  flex-direction: row;
  justify-content: space-between;
  gap: 12px;
  margin-top: 12px;
}
[data-theme="radar"] .portrait {
  display: flex;
  flex: 1;
  align-items: center;
  gap: 10px;
  min-width: 0;
  max-width: none;
  width: auto;
  margin: 0;
  padding: 0;
  background: none;
  box-shadow: none;
  transform: none;
}
[data-theme="radar"] .portrait::before {
  display: none;
}
[data-theme="radar"] .portrait-image {
  width: 54px;
  flex-shrink: 0;
  border-radius: 50%;
}
[data-theme="radar"] .portrait figcaption {
  color: var(--ink);
  padding: 0;
  text-align: left;
}
[data-theme="radar"] .journal-type {
  font-family: inherit;
}
[data-theme="radar"] .score-block {
  width: auto;
  text-align: right;
}
[data-theme="radar"] .score-line {
  justify-content: flex-end;
}
[data-theme="radar"] .score {
  font-size: 32px;
}
[data-theme="radar"] .tier-track {
  margin-left: auto;
  max-width: 130px;
}
[data-theme="radar"] .entries-page {
  background: none;
}
.radar-pair {
  --plot-color: var(--rose);
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 240px), 1fr));
  gap: 16px;
}
.feelings-radar {
  --plot-color: var(--cool);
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
@media (max-width: 600px) {
  .affection-journal {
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
  .score-block {
    min-width: 0;
  }
  .score {
    font-size: 42px;
  }
  .entries-page {
    padding: 13px 22px;
  }
  .sheet-tabs {
    padding-right: 0;
  }
  .reading {
    min-height: 46px;
    padding-block: 6px;
  }
  .close-journal {
    background: transparent;
  }
}
@media (prefers-reduced-motion: reduce) {
  .heartbeat {
    animation: none;
  }
  .reading-track i {
    transition: none;
  }
}
</style>
