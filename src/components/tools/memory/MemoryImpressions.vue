<template>
  <div class="space-y-4">
    <p v-if="loading" class="py-8 text-sm text-(--muted)">{{ t("ui.memory.loading") }}</p>

    <section v-else-if="unavailable" class="stage-card p-5 text-sm">
      <p>{{ t("ui.memory.impressions.unavailable") }}</p>
      <p class="mt-2 text-xs text-(--muted)">
        {{ t(`ui.memory.impressions.reason.${unavailable}`) }}
      </p>
      <button type="button" class="stage-btn mt-3" @click="load">
        <RefreshCw :size="15" />
        {{ t("ui.memory.refresh") }}
      </button>
    </section>

    <section v-else-if="error" class="stage-card p-5 text-sm">
      <p class="text-(--troubled)">{{ t("ui.memory.loadFailed") }}</p>
      <p class="mt-2 text-xs break-words text-(--muted)">{{ error }}</p>
      <button type="button" class="stage-btn mt-3" @click="load">
        <RefreshCw :size="15" />
        {{ t("ui.memory.refresh") }}
      </button>
    </section>

    <template v-else-if="runtime">
      <div class="rounded-xl border border-(--rule) bg-(--slip) px-4 pt-3.5 pb-3">
        <div class="flex items-center justify-between gap-3">
          <div>
            <p class="text-xs font-medium text-(--muted)">
              {{ t("ui.memory.impressions.progressTitle") }}
            </p>
            <p class="font-journal mt-1 flex items-baseline gap-1.5 leading-none tabular-nums">
              <strong class="text-[32px] font-medium text-(--accent-color)">{{ counted }}</strong>
              <span class="text-sm text-(--muted)">/ {{ runtime.updateInterval }}</span>
            </p>
          </div>
          <span
            aria-hidden="true"
            class="hidden size-11 shrink-0 -rotate-12 place-items-center rounded-full border border-dashed border-current text-(--accent-color) outline outline-offset-2 outline-current sm:grid"
          >
            <Sparkles :size="23" :stroke-width="1.5" />
          </span>
        </div>
        <div aria-hidden="true" class="mt-2.5 h-[3px] overflow-hidden rounded-full bg-(--rule)">
          <div class="h-full bg-(--accent-color)" :style="{ width: percent + '%' }"></div>
        </div>
        <div
          class="mt-2 flex flex-wrap items-center justify-between gap-x-3 gap-y-1 text-xs text-(--muted)"
        >
          <span class="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span v-if="!runtime.enabled" class="rounded-full border border-(--rule) px-2 py-0.5">
              {{ t("ui.memory.impressions.disabled") }}
            </span>
            <span
              v-if="runtime.isUpdating"
              class="rounded-full border border-(--accent-color)/60 px-2 py-0.5 text-(--accent-color)"
            >
              {{ t("ui.memory.impressions.updating") }}
            </span>
            <span v-if="runtime.hasPending" class="rounded-full border border-(--rule) px-2 py-0.5">
              {{ t("ui.memory.impressions.pending") }}
            </span>
            <span>
              {{
                reached
                  ? t("ui.memory.impressions.progressReady")
                  : t("ui.memory.impressions.progressLeft", { n: remaining })
              }}
            </span>
          </span>
          <span class="tabular-nums">
            {{
              t("ui.memory.impressions.updatedAt", {
                time: formatTime(runtime.bank.meta.updated_at),
              })
            }}
          </span>
        </div>
      </div>

      <details v-for="section in sections" :key="section.key" class="stage-card group">
        <summary
          class="flex cursor-pointer list-none flex-wrap items-center gap-x-2 gap-y-1 px-4 py-3 [&::-webkit-details-marker]:hidden"
        >
          <component :is="section.icon" :size="15" class="shrink-0 text-(--accent-color)" />
          <h4 class="text-sm font-semibold">{{ section.label }}</h4>
          <span class="min-w-0 flex-1 truncate text-xs text-(--muted)">{{ section.hint }}</span>
          <span v-if="section.stat" class="text-xs text-(--muted) tabular-nums">
            {{ t("ui.memory.impressions.stored", { n: section.stat.storedChars }) }}
          </span>
          <ChevronRight
            :size="15"
            class="shrink-0 text-(--muted) transition-transform duration-200 group-open:rotate-90"
          />
        </summary>
        <div class="border-t border-(--rule) px-4 py-3">
          <MarkdownText v-if="section.text" :content="section.text" class="break-words" />
          <p v-else class="text-sm text-(--muted)">
            {{ t("ui.memory.impressions.emptySection") }}
          </p>
        </div>
      </details>
    </template>

    <p v-else class="py-8 text-sm text-(--muted)">
      {{ t("ui.memory.impressions.emptySection") }}
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { MarkdownText } from "@/components/base";
import {
  BookText,
  ChevronRight,
  Handshake,
  MessageSquare,
  RefreshCw,
  Sparkles,
  UserRound,
} from "@lucide/vue";
import type { GameRole } from "@/stores/modules/game/state";
import {
  getMemoryDebugOverview,
  getRoleMemorySnapshot,
  type MemoryRuntimeNote,
  type RoleMemorySnapshot,
} from "@/api/services/memory-debug";

const props = defineProps<{ role?: GameRole }>();
const { t } = useI18n();

const SECTION_ORDER = ["user_info", "promises", "long_term", "short_term"] as const;
const SECTION_ICONS = {
  user_info: UserRound,
  promises: Handshake,
  long_term: BookText,
  short_term: MessageSquare,
} as const;

const snapshot = ref<RoleMemorySnapshot | null>(null);
const unavailable = ref<MemoryRuntimeNote | null>(null);
const loading = ref(false);
const error = ref("");

const runtime = computed(() => snapshot.value?.runtime ?? null);
const remaining = computed(() =>
  runtime.value
    ? Math.max(0, runtime.value.updateInterval - runtime.value.accumulatedVisibleCount)
    : 0,
);
const reached = computed(() => !!runtime.value && remaining.value === 0);
const percent = computed(() => {
  if (!runtime.value || runtime.value.updateInterval <= 0) return 0;
  return Math.min(
    100,
    Math.round((runtime.value.accumulatedVisibleCount / runtime.value.updateInterval) * 100),
  );
});
// 计数上限对齐更新间隔，避免已超过阈值时出现 23 / 20 这种读数
const counted = computed(() => {
  if (!runtime.value || runtime.value.updateInterval <= 0) return 0;
  return Math.min(runtime.value.accumulatedVisibleCount, runtime.value.updateInterval);
});

const sections = computed(() => {
  const current = runtime.value;
  if (!current) return [];
  const stats = new Map(current.sections.map((item) => [item.key, item]));
  return SECTION_ORDER.map((key) => ({
    key,
    icon: SECTION_ICONS[key],
    label: t(`ui.memory.impressions.section.${key}`),
    hint: t(`ui.memory.impressions.sectionHint.${key}`),
    text: current.bank.data[key],
    stat: stats.get(key),
  }));
});

function formatTime(value: string) {
  if (!value) return "—";
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? value
    : new Intl.DateTimeFormat(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
      }).format(date);
}

async function load() {
  const roleId = props.role?.roleId;
  if (!roleId || loading.value) return;
  loading.value = true;
  error.value = "";
  unavailable.value = null;
  try {
    const overview = await getMemoryDebugOverview().catch(() => null);
    const info = overview?.roles.find((item) => item.roleId === roleId);
    if (info && !info.runtimePresent) {
      snapshot.value = null;
      unavailable.value = info.runtimeNote ?? "not_synced_yet";
      return;
    }
    snapshot.value = await getRoleMemorySnapshot(roleId);
  } catch (caught) {
    snapshot.value = null;
    error.value = String(caught);
  } finally {
    loading.value = false;
  }
}

watch(() => props.role?.roleId, load, { immediate: true });

// 标题栏的刷新入口重载整份快照，压缩进度与下方四段印象一起更新
defineExpose({ refresh: load });
</script>
