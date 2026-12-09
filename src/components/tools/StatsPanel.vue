<template>
  <div class="flex flex-col gap-3">
    <Button
      type="nav"
      class="flex items-center gap-2 px-4 py-2 text-white transition-colors"
      :active="open"
      v-show="!uiStore.showSettings"
      @click="toggle"
    >
      <Gauge :size="18" class="shrink-0" />
      <h3 class="m-0 hidden text-lg font-bold xl:block">{{ $t("ui.stats.title") }}</h3>
    </Button>

    <GlassStage :open="open" :label="$t('ui.stats.title')" @close="open = false">
      <GlassSplit pane="main" class="max-w-[560px]" :title="$t('ui.stats.title')">
        <template #lead>
          <Gauge :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
        </template>
        <template #actions>
          <span class="shrink-0 text-xs text-(--muted) tabular-nums">
            {{ $t("ui.stats.count", { count: store.entries.length }) }}
          </span>
        </template>

        <p
          v-if="store.entries.length === 0"
          class="rounded-xl border border-dashed border-(--rule) px-4 py-8 text-center text-sm text-(--muted)"
        >
          {{ $t("ui.stats.empty") }}
        </p>
        <ul v-else class="stage-list overflow-hidden">
          <li v-for="entry in store.entries" :key="entry.key" class="px-4 py-3">
            <div class="flex items-baseline gap-3">
              <p class="min-w-0 flex-1 truncate text-sm font-medium text-(--ink)">
                {{ entry.name }}
              </p>
              <span class="shrink-0 text-sm font-semibold text-(--ink) tabular-nums">
                {{ formatValue(entry.value) }}
                <span v-if="entry.unit" class="text-xs font-normal text-(--muted)">
                  {{ entry.unit }}
                </span>
              </span>
            </div>
            <div
              v-if="rangeRatio(entry) !== null"
              class="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-white/10"
            >
              <div
                class="h-full rounded-full bg-(--stage-accent) transition-all duration-300"
                :style="{ width: `${rangeRatio(entry) ?? 0}%` }"
              ></div>
            </div>
            <p v-if="entry.description" class="mt-1 text-xs leading-relaxed text-(--muted)">
              {{ entry.description }}
            </p>
          </li>
        </ul>
        <p class="mt-4 px-1 text-xs leading-relaxed text-(--muted)">
          {{ $t("ui.stats.hint") }}
        </p>
      </GlassSplit>
    </GlassStage>
  </div>
</template>

<script setup lang="ts">
import { ref, watch } from "vue";
import { Gauge } from "@lucide/vue";
import type { StatEntry } from "@/api/services/stats";
import Button from "@/components/base/widget/Button.vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import GlassStage from "@/components/ui/GlassStage.vue";
import { useStatsStore } from "@/stores/modules/stats";
import { useUIStore } from "@/stores/modules/ui/ui";

const store = useStatsStore();
const uiStore = useUIStore();

const open = ref(false);

function toggle() {
  open.value = !open.value;
  if (open.value) void store.refresh();
}

/** 整数不带小数，小数最多两位。 */
function formatValue(value: number): string {
  return Number.isInteger(value) ? String(value) : String(Number(value.toFixed(2)));
}

/** 有上下限的数值显示进度条：返回 0~100 的百分比，没有范围时返回 null。 */
function rangeRatio(entry: StatEntry): number | null {
  if (entry.min === null || entry.max === null || entry.max <= entry.min) return null;
  const ratio = ((entry.value - entry.min) / (entry.max - entry.min)) * 100;
  return Math.min(100, Math.max(0, ratio));
}

watch(
  () => uiStore.showSettings,
  (show) => {
    if (show) open.value = false;
  },
);
</script>
