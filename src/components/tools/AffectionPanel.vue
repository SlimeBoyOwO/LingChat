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

  <button
    v-else-if="entry === 'stories'"
    type="button"
    class="inline-flex shrink-0 items-center gap-1 text-sm text-(--stage-accent) underline-offset-4 transition-opacity hover:underline hover:opacity-85"
    aria-haspopup="dialog"
    @click="openJournal"
  >
    <BookHeart :size="15" /> {{ t("ui.affection.openJournal") }} <ChevronRight :size="14" />
  </button>

  <Teleport to="body">
    <dialog
      ref="journal"
      tabindex="-1"
      :data-mode="appearance.affectionDarkMode ? 'dark' : 'light'"
      :data-backdrop="visible ? (fullscreen ? 'photo' : 'book') : undefined"
      :aria-label="t('ui.affection.journalTitle')"
      class="affection-journal fixed inset-0 m-0 size-full max-h-none max-w-none overflow-hidden border-0 bg-transparent p-0"
      @close="onClosed"
      @keydown.esc.prevent.stop="!$event.repeat && cancelJournal()"
      @keydown.stop
      @touchstart.stop
      @touchend.stop
    >
      <div class="journal-backdrop" aria-hidden="true"></div>
      <Transition name="journal-fade" @after-leave="finishClose">
        <div v-if="visible" class="journal-shell relative isolate size-full overflow-hidden">
          <Transition
            name="journal-mode"
            @before-enter="activateView"
            @before-leave="deactivateView"
          >
            <component
              :is="fullscreen ? FullscreenAffectionJournal : CompactAffectionJournal"
              :key="fullscreen ? 'fullscreen' : 'compact'"
              v-bind="viewProps"
              :role="role"
              @close="close"
              @toggle-size="toggleSize"
              @image-error="onImageError"
            >
              <template #score="{ compact }">
                <div
                  v-if="enabled && tier && average !== null"
                  class="score-block"
                  :class="
                    compact
                      ? 'journal-narrow:min-w-0 w-full max-w-[185px]'
                      : 'flex flex-wrap items-baseline justify-between gap-x-[0.6rem] gap-y-1'
                  "
                >
                  <p
                    class="score-label leading-[1.5] text-(--muted)"
                    :class="compact ? 'text-[13px]' : 'text-[max(12px,0.8125rem)]'"
                  >
                    {{ t("ui.affection.average") }}
                  </p>
                  <div
                    class="score-line flex flex-wrap items-baseline gap-x-3"
                    :class="{ 'ms-auto justify-end': !compact }"
                  >
                    <strong
                      class="score tabular-nums"
                      :class="
                        compact
                          ? 'journal-narrow:text-[42px] text-[52px] leading-[1.04] font-medium text-(--ink)'
                          : 'text-[1.45rem] leading-[1.15] font-semibold'
                      "
                      >{{ average }}</strong
                    >
                    <span
                      class="tier-name inline-flex items-center gap-1.5"
                      :class="[
                        compact ? 'text-[16px] font-[650]' : 'text-[0.875rem] font-semibold',
                        negativePeak > 60 ? 'text-(--troubled)' : 'text-(--rose)',
                      ]"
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
                  <div
                    v-if="nextTier"
                    class="tier-track overflow-hidden rounded-full"
                    :class="
                      compact
                        ? 'mt-2 h-[3px] bg-(--rule)'
                        : 'mt-[2px] h-[2px] basis-full bg-(--track)'
                    "
                    aria-hidden="true"
                  >
                    <div
                      class="h-full bg-(--binding)"
                      :style="{ width: nextTier.progress + '%' }"
                    ></div>
                  </div>
                  <p
                    class="progress-note leading-[1.5] text-(--muted)"
                    :class="
                      compact
                        ? 'mt-[7px] text-[13px]'
                        : 'basis-full text-end text-[max(11px,0.75rem)]'
                    "
                  >
                    {{
                      nextTier
                        ? t("ui.affection.nextTier", {
                            tier: t("ui.affection.tier." + nextTier.key),
                            points: nextTier.points,
                          })
                        : t("ui.affection.maxTier")
                    }}
                  </p>
                </div>
              </template>
              <template #mood="{ compact }">
                <p
                  v-if="enabled && negativeSummary.length"
                  class="mood-note flex items-start gap-2 leading-[1.5] text-(--troubled)"
                  :class="compact ? 'mt-[16px] text-[13px]' : 'mb-3 text-[max(12px,0.8125rem)]'"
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
              <template #readings="{ panelId, compact }">
                <template v-if="affection">
                  <div
                    v-if="negative"
                    class="sheet-tabs flex gap-5"
                    :class="
                      compact
                        ? 'journal-narrow:pr-0 border-b border-(--rule) pr-[60px]'
                        : 'mb-2 items-center'
                    "
                    role="tablist"
                    :aria-label="t('ui.affection.title')"
                  >
                    <button
                      v-for="tab in tabs"
                      :id="panelId + '-' + tab"
                      :key="tab"
                      type="button"
                      role="tab"
                      class="text-(--muted) aria-selected:text-(--rose)"
                      :class="
                        compact
                          ? 'relative cursor-pointer pt-[3px] pb-[10px] text-[16px] leading-[1.4] font-[650] aria-selected:after:absolute aria-selected:after:inset-x-0 aria-selected:after:-bottom-px aria-selected:after:h-[3px] aria-selected:after:bg-(--rose)'
                          : 'border-b-2 border-transparent py-1 text-[max(13px,0.875rem)] font-[550] aria-selected:border-current'
                      "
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
                  <h3
                    v-else
                    class="single-title"
                    :class="
                      compact
                        ? 'journal-narrow:pr-0 border-b border-(--rule) pt-[3px] pr-[60px] pb-[10px] text-[16px] leading-[1.4] font-[650]'
                        : 'mb-2 flex items-center font-semibold text-(--ink)'
                    "
                  >
                    {{ t("ui.affection.dimensionsTitle") }}
                  </h3>
                  <div
                    :id="panelId + '-entries'"
                    :role="negative ? 'tabpanel' : undefined"
                    :aria-labelledby="negative ? panelId + '-' + activeTab : undefined"
                    :tabindex="negative ? 0 : undefined"
                  >
                    <dl class="reading-list">
                      <div
                        v-for="row in readings"
                        :key="row.key"
                        class="reading flex items-center justify-between gap-[14px]"
                        :class="
                          compact
                            ? 'journal-narrow:min-h-[46px] journal-narrow:py-[6px] min-h-[54px] border-b border-(--rule) py-[8px]'
                            : 'min-h-[clamp(46px,7.4vh,68px)] py-2'
                        "
                      >
                        <dt>
                          <span
                            class="reading-name block"
                            :class="
                              compact
                                ? 'text-[15px] leading-[1.4] font-[650]'
                                : 'text-[max(12px,0.8125rem)] font-semibold text-(--muted)'
                            "
                            >{{ row.label }}</span
                          >
                          <span
                            class="reading-description block"
                            :class="
                              compact
                                ? 'mt-[2px] text-[12px] leading-[1.45] text-(--muted)'
                                : 'mt-[0.15rem] text-[max(14px,1rem)] leading-[1.55]'
                            "
                            >{{ row.description }}</span
                          >
                        </dt>
                        <dd
                          class="reading-value flex items-center data-overflow:font-extrabold"
                          :data-overflow="row.value > 100 || undefined"
                          :class="[
                            compact
                              ? 'gap-[10px] text-[18px] font-[650]'
                              : 'gap-[0.65rem] text-[1.1rem] font-semibold',
                            activeTab === 'negative' || row.value < 0
                              ? 'text-(--cool)'
                              : 'text-(--rose)',
                          ]"
                        >
                          <span
                            aria-hidden="true"
                            class="reading-track bg-(--track)"
                            :class="
                              compact
                                ? 'h-[3px] w-[clamp(35px,5vw,68px)]'
                                : 'h-[2px] w-[clamp(26px,4vw,64px)]'
                            "
                            ><i
                              class="block h-full bg-current transition-[width] duration-250 ease-[ease] motion-reduce:transition-none"
                              :class="compact ? 'opacity-70' : 'opacity-75'"
                              :style="{ width: Math.min(100, Math.max(0, row.value)) + '%' }"
                            ></i
                          ></span>
                          <span class="min-w-[2.5ch] text-end tabular-nums">{{
                            Math.round(row.value)
                          }}</span>
                        </dd>
                      </div>
                    </dl>
                  </div>
                  <section
                    v-if="recentChange"
                    class="mt-[17px] border-l-2 border-(--binding) pl-[12px] text-[13px] leading-[1.55]"
                  >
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
                          :class="entry.improved ? 'text-(--improved)' : 'text-(--rose)'"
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
                <p v-else class="py-[44px] text-[15px] text-(--muted)">
                  {{ t("ui.affection.noData") }}
                </p>

                <details
                  class="journal-help group mt-[11px] text-[13px] leading-[1.55] text-(--muted)"
                >
                  <summary
                    class="flex min-h-[30px] cursor-pointer list-none items-center gap-2 hover:text-(--ink)"
                  >
                    <Info :size="14" />{{ t("ui.affection.introTitle")
                    }}<ChevronDown :size="14" class="ml-auto group-open:rotate-180" />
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
        avatarUrl: avatarUrl.value,
        sceneImage: backgroundImageUrl(uiStore.currentBackground),
        sceneName: gameStore.currentScene?.scene_name,
        enabled: enabled.value,
        initialSection: initialSection.value,
      }
    : { avatarUrl: avatarUrl.value, dark: appearance.affectionDarkMode },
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
  if (!visible.value || journal.value?.open) return;
  journal.value?.show();
  journal.value?.focus({ preventScroll: true });
  setBackgroundInert(true);
}

// 非模态时背景不再自动失效，手动挡住焦点与指针，效果与模态一致
function setBackgroundInert(inert: boolean) {
  const root = document.getElementById("app");
  if (root) root.inert = inert;
}
function close() {
  visible.value = false;
}
function closeDialog() {
  journal.value?.close();
  setBackgroundInert(false);
}
function finishClose() {
  if (!visible.value) closeDialog();
}
function onClosed() {
  if (journal.value?.open) return;
  setBackgroundInert(false);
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
onDeactivated(() => closeDialog());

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
  closeDialog();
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
  z-index: 9998;
}
.journal-backdrop {
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: rgb(16 23 31 / 0%);
  backdrop-filter: blur(0);
  transition:
    background-color 0.28s ease,
    backdrop-filter 0.28s ease;
}
.affection-journal[data-backdrop="book"] .journal-backdrop {
  background: rgb(16 23 31 / 49%);
  backdrop-filter: blur(4px);
}
.affection-journal[data-backdrop="photo"] .journal-backdrop {
  background: rgb(0 0 0 / 55%);
  backdrop-filter: blur(24px);
}
@starting-style {
  .affection-journal[data-backdrop] .journal-backdrop {
    background: rgb(16 23 31 / 0%);
    backdrop-filter: blur(0);
  }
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
