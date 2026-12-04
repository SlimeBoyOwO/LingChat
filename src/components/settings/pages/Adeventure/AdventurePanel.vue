<template>
  <section class="bond-graph">
    <header class="flex flex-wrap items-center justify-between gap-2 py-3">
      <p class="text-sm text-(--muted)">
        {{ t("settings.adventurePanel.header.title") }}
        <span class="ml-1 tabular-nums">{{ completedCount }} / {{ totalCount }}</span>
      </p>
      <div v-if="adventures.length" class="flex items-center gap-1 text-(--binding)">
        <button
          type="button"
          class="zoom-button"
          :aria-label="t('settings.adventurePanel.zoom.zoomOut')"
          :disabled="zoomLevel <= minZoom"
          @click="zoomOut"
        >
          <Minus :size="15" />
        </button>
        <button
          type="button"
          class="min-w-12 text-xs tabular-nums"
          :title="t('settings.adventurePanel.zoom.reset')"
          :aria-label="t('settings.adventurePanel.zoom.reset')"
          @click="resetZoom"
        >
          {{ Math.round(zoomLevel * 100) }}%
        </button>
        <button
          type="button"
          class="zoom-button"
          :aria-label="t('settings.adventurePanel.zoom.zoomIn')"
          :disabled="zoomLevel >= maxZoom"
          @click="zoomIn"
        >
          <Plus :size="15" />
        </button>
      </div>
    </header>
    <p v-if="loading" class="empty">{{ t("settings.shared.loading") }}</p>
    <p v-else-if="!adventures.length" class="empty">
      {{ t("settings.adventurePanel.empty.noAdventures") }}
    </p>
    <div
      v-else
      class="graph-viewport"
      tabindex="0"
      :aria-label="t('settings.adventurePanel.header.title')"
    >
      <div
        class="relative overflow-hidden"
        :style="{ width: graphWidth * zoomLevel + 'px', height: graphHeight * zoomLevel + 'px' }"
      >
        <div class="absolute top-0 left-0 origin-top-left" :style="graphContainerStyle">
          <svg
            aria-hidden="true"
            class="pointer-events-none absolute inset-0"
            :width="graphWidth"
            :height="graphHeight"
          >
            <defs>
              <marker
                :id="arrowId"
                markerWidth="8"
                markerHeight="8"
                refX="6"
                refY="4"
                orient="auto"
              >
                <path d="M0,1 L6,4 L0,7" fill="none" stroke="var(--binding)" />
              </marker>
            </defs>
            <path
              v-for="edge in connections"
              :key="edge.from + '-' + edge.to"
              :d="edge.path"
              fill="none"
              stroke="var(--binding)"
              stroke-width="1.6"
              :stroke-dasharray="edge.locked ? '3 4' : undefined"
              :marker-end="'url(#' + arrowId + ')'"
            />
          </svg>
          <button
            v-for="adventure in adventures"
            :key="adventure.adventure_folder"
            type="button"
            class="story-card"
            :style="getNodeStyle(adventure.adventure_folder)"
            :data-status="displayStatus(adventure)"
            :disabled="starting || !['unlocked', 'completed'].includes(displayStatus(adventure))"
            @click="handleNodeClick(adventure)"
          >
            <span class="flex items-center justify-between gap-2 text-xs text-(--binding)"
              ><Book :size="16" />{{ getStatusText(displayStatus(adventure)) }}</span
            >
            <strong class="line-clamp-2">{{ adventure.name }}</strong>
            <span class="line-clamp-2 text-xs text-(--muted)">{{ adventure.description }}</span>
            <span v-if="displayStatus(adventure) === 'locked'" class="hint"
              ><LockKeyhole :size="12" />{{ getNodeHint(adventure) }}</span
            >
            <span v-else-if="adventure.recommand_start" class="hint"
              >{{ t("settings.adventurePanel.node.recommendStart") }}
              {{ adventure.recommand_start }}</span
            >
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref, useId, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useAdventureStore } from "@/stores/modules/adventure";
import type { AdventureInfo } from "@/api/services/adventure";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { Book, LockKeyhole, Minus, Plus } from "@lucide/vue";
import { useRouter } from "vue-router";

interface Props {
  characterFolder: string;
}

interface Connection {
  from: string;
  to: string;
  path: string;
  locked: boolean;
}

const gameStore = useGameStore();
const uiStore = useUIStore();
const { t } = useI18n();

const props = defineProps<Props>();
const emit = defineEmits<{ close: [] }>();
const router = useRouter();
const arrowId = useId();
const starting = ref(false);
const adventureStore = useAdventureStore();

const loading = computed(() => adventureStore.loading);
const adventures = computed(() => adventureStore.sortedAdventures);
const completedCount = computed(() => adventureStore.completedCount);
const totalCount = computed(() => adventures.value.length);

// 缩放相关
const zoomLevel = ref(1);
const minZoom = 0.5;
const maxZoom = 2;
const zoomStep = 0.1;

const zoomIn = () => (zoomLevel.value = Math.min(maxZoom, zoomLevel.value + zoomStep));
const zoomOut = () => (zoomLevel.value = Math.max(minZoom, zoomLevel.value - zoomStep));
const resetZoom = () => (zoomLevel.value = 1);

const graphContainerStyle = computed(() => ({
  transform: `scale(${zoomLevel.value})`,
  width: `${graphWidth.value}px`,
  height: `${graphHeight.value}px`,
}));

// 布局常量
const COLUMN_WIDTH = 285;
const NODE_WIDTH = 241;
const NODE_HEIGHT = 145;
const NODE_GAP = 16;
const PADDING_X = 14;
const PADDING_Y = 14;

// 列分配算法
const adventureColumns = computed(() => {
  const columns: AdventureInfo[][] = [];
  const assigned = new Map<string, number>();
  const sorted = [...adventures.value].sort((a, b) => a.order - b.order);

  for (const adv of sorted) {
    const prereq = adv.unlock_conditions?.find((c) => c.type === "adventure_completed");

    let columnIndex = 0;
    if (prereq?.adventure_folder) {
      const prereqColumn = assigned.get(prereq.adventure_folder);
      if (prereqColumn !== undefined) {
        columnIndex = prereqColumn + 1;
      }
    }

    while (columns.length <= columnIndex) {
      columns.push([]);
    }

    columns[columnIndex]!.push(adv);
    assigned.set(adv.adventure_folder, columnIndex);
  }
  return columns;
});

const graphWidth = computed(() => {
  const columnCount = adventureColumns.value.length;
  return Math.max(280, PADDING_X * 2 + columnCount * COLUMN_WIDTH + NODE_WIDTH - COLUMN_WIDTH);
});

const graphHeight = computed(() => {
  let maxNodesInColumn = 1;
  for (const column of adventureColumns.value) {
    maxNodesInColumn = Math.max(maxNodesInColumn, column.length);
  }
  const maxColumnHeight = maxNodesInColumn * NODE_HEIGHT + (maxNodesInColumn - 1) * NODE_GAP;
  return Math.max(180, PADDING_Y * 2 + maxColumnHeight);
});

const nodeLayouts = computed(() => {
  const layouts = new Map<string, { x: number; y: number; width: number; height: number }>();

  adventureColumns.value.forEach((column, colIndex) => {
    const nodeCount = column.length;
    const totalColumnHeight = nodeCount * NODE_HEIGHT + (nodeCount - 1) * NODE_GAP;
    const startY = (graphHeight.value - totalColumnHeight) / 2;

    column.forEach((adv, rowIndex) => {
      layouts.set(adv.adventure_folder, {
        x: PADDING_X + colIndex * COLUMN_WIDTH,
        y: startY + rowIndex * (NODE_HEIGHT + NODE_GAP),
        width: NODE_WIDTH,
        height: NODE_HEIGHT,
      });
    });
  });

  return layouts;
});

// 提供给模板的独立节点样式
const getNodeStyle = (folder: string) => {
  const layout = nodeLayouts.value.get(folder);
  if (!layout) return { display: "none" };
  return {
    left: `${layout.x}px`,
    top: `${layout.y}px`,
    width: `${layout.width}px`,
    height: `${layout.height}px`,
  };
};

const connections = computed<Connection[]>(() => {
  const result: Connection[] = [];

  adventures.value.forEach((toAdv) => {
    const prereq = toAdv.unlock_conditions?.find((c) => c.type === "adventure_completed");

    if (prereq?.adventure_folder) {
      const fromAdv = adventures.value.find((a) => a.adventure_folder === prereq.adventure_folder);
      if (!fromAdv) return;

      // 直接从字典中取位置，精准无误
      const fromPos = nodeLayouts.value.get(fromAdv.adventure_folder);
      const toPos = nodeLayouts.value.get(toAdv.adventure_folder);

      if (!fromPos || !toPos) return;

      // 计算连接点
      const fromX = fromPos.x + fromPos.width;
      const fromY = fromPos.y + fromPos.height / 2;
      const toX = toPos.x;
      const toY = toPos.y + toPos.height / 2;

      // 贝塞尔曲线控制点（稍微增大 offset 让曲线更平滑）
      const controlOffset = Math.max(40, Math.abs(toX - fromX) * 0.4);
      const path = `M ${fromX} ${fromY} C ${fromX + controlOffset} ${fromY}, ${toX - controlOffset} ${toY}, ${toX - 4} ${toY}`;

      result.push({
        from: fromAdv.adventure_folder,
        to: toAdv.adventure_folder,
        path,
        locked: displayStatus(toAdv) === "locked",
      });
    }
  });

  return result;
});

watch(
  () => props.characterFolder,
  async (folder) => {
    try {
      await adventureStore.fetchCharacterAdventures(folder);
    } catch (error) {
      console.error("获取角色羁绊失败:", error);
    }
  },
  { immediate: true },
);

/**
 * 剧本互斥：已经有剧本在跑时，除「正在进行」的那一个之外，其余节点一律按锁定渲染。
 * 后端 start_adventure 有同款校验兜底，这里只是让玩家点不下去。
 */
const lockedByRunningScript = (adventure: AdventureInfo) =>
  !!gameStore.runningScript && adventure.status !== "in_progress";

const displayStatus = (adventure: AdventureInfo) =>
  lockedByRunningScript(adventure) ? "locked" : adventure.status;

const getStatusText = (status: string) => {
  switch (status) {
    case "completed":
      return t("settings.adventurePanel.status.completed");
    case "in_progress":
      return t("settings.adventurePanel.status.inProgress");
    case "unlocked":
      return t("settings.adventurePanel.status.unlocked");
    default:
      return t("settings.adventurePanel.status.locked");
  }
};

const getNodeHint = (adventure: AdventureInfo): string => {
  if (lockedByRunningScript(adventure)) return t("settings.adventurePanel.lock.scriptRunning");
  if (!adventure.unlock_conditions || adventure.unlock_conditions.length === 0)
    return t("settings.adventurePanel.unlock.autoUnlock");
  const hints: string[] = [];
  for (const cond of adventure.unlock_conditions) {
    if (cond.type === "chat_count")
      hints.push(t("settings.adventurePanel.unlock.chatCount", { count: cond.threshold }));
    else if (cond.type === "time_range") hints.push(`${cond.start_hour}:00-${cond.end_hour}:00`);
    else if (cond.type === "adventure_completed")
      hints.push(t("settings.adventurePanel.unlock.prereqAdventure"));
    else if (cond.type === "achievement_unlocked")
      hints.push(t("settings.adventurePanel.unlock.achievement"));
  }
  return hints.join(" · ");
};

const handleNodeClick = async (adventure: AdventureInfo) => {
  // 已通关的羁绊可以重玩：完成后仍保留「已完成」标记，重玩期间按进行中显示
  const status = displayStatus(adventure);
  if (starting.value || (status !== "unlocked" && status !== "completed")) return;
  starting.value = true;
  try {
    await router.push("/chat");
    gameStore.enterStoryMode(adventure.adventure_folder);
    await adventureStore.startAdventure(adventure.adventure_folder);
    uiStore.showSettings = false;
    emit("close");
  } catch (error) {
    // 后端拒绝（互斥守卫等）时不能留下刚置上的剧情模式标记。
    // 这条提示必须无条件显示，否则角色没配 tips.txt 时玩家会看到「点了没反应」
    gameStore.exitStoryMode();
    emit("close");
    console.error("启动冒险失败:", error);
    uiStore.showNotification({
      type: "error",
      title: t("settings.adventure.lock.title"),
      message: typeof error === "string" ? error : t("settings.adventure.lock.running"),
      skipTipsCheck: true,
    });
  } finally {
    starting.value = false;
  }
};
</script>

<style scoped>
.graph-viewport {
  max-height: 44dvh;
  min-height: 150px;
  overflow: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  scrollbar-color: var(--binding) transparent;
  border: 1px solid var(--rule);
  border-radius: 5px;
  background:
    radial-gradient(var(--rule) 0.8px, transparent 1px) 0 0 / 15px 15px,
    var(--panel);
}
.zoom-button {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: 50%;
  border: 1px solid var(--rule);
}
.zoom-button:disabled {
  opacity: 0.45;
}
.empty {
  padding: 30px 0;
  color: var(--muted);
}
.story-card {
  position: absolute;
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 12px;
  text-align: left;
  border: 1px solid var(--binding);
  border-radius: 5px;
  background: var(--node-paper);
  color: var(--ink);
}
.story-card:enabled:hover {
  box-shadow: 0 2px 9px #30353429;
}
.story-card[data-status="locked"] {
  border: 1px dashed var(--rule);
}
.story-card[data-status="completed"] {
  border-left: 3px solid var(--improved);
}
.hint {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-top: auto;
  font-size: 11px;
  color: var(--muted);
}
</style>
