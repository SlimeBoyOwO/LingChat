<template>
  <section class="bond-graph flex min-h-0 flex-1 flex-col">
    <header
      class="mx-4 flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-(--rule) py-3 md:mx-7 md:pt-6"
    >
      <h3 class="font-journal flex items-center gap-2 text-lg font-bold md:text-2xl">
        <BookHeart :size="20" class="text-(--rose)" />{{ t("ui.affection.bondStories") }}
      </h3>
      <div v-if="adventures.length" class="flex items-center gap-1 text-(--binding)">
        <button
          type="button"
          class="grid size-[28px] place-items-center rounded-full border border-(--rule) disabled:opacity-45"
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
          class="grid size-[28px] place-items-center rounded-full border border-(--rule) disabled:opacity-45"
          :aria-label="t('settings.adventurePanel.zoom.zoomIn')"
          :disabled="zoomLevel >= maxZoom"
          @click="zoomIn"
        >
          <Plus :size="15" />
        </button>
      </div>
    </header>
    <p v-if="loading" class="py-[30px] text-(--muted)">{{ t("settings.shared.loading") }}</p>
    <p v-else-if="!adventures.length" class="py-[30px] text-(--muted)">
      {{ t("settings.adventurePanel.empty.noAdventures") }}
    </p>
    <div
      v-else
      class="graph-viewport journal-rules min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] overflow-auto overscroll-contain"
      tabindex="0"
      :aria-label="t('settings.adventurePanel.header.title')"
    >
      <div
        class="relative mx-auto overflow-hidden"
        :style="{ width: graphWidth * zoomLevel + 'px', height: graphHeight * zoomLevel + 'px' }"
      >
        <div class="absolute top-0 left-0 origin-top-left" :style="graphContainerStyle">
          <svg
            aria-hidden="true"
            class="pointer-events-none absolute inset-0"
            :width="graphWidth"
            :height="graphHeight"
          >
            <g
              v-for="edge in connections"
              :key="edge.key"
              :class="edge.locked ? 'text-(--pencil)' : 'text-(--binding)'"
            >
              <path
                :d="edge.d"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                :stroke-dasharray="edge.locked ? '3 5' : undefined"
              />
              <circle
                v-for="(point, i) in edge.ends"
                :key="i"
                :cx="point[0]"
                :cy="point[1]"
                r="2.5"
                fill="currentColor"
              />
            </g>
          </svg>
          <button
            v-for="adventure in adventures"
            :key="adventure.adventure_folder"
            type="button"
            class="story-card group absolute flex flex-col items-center gap-1 rounded-sm px-1 text-center text-(--binding) enabled:cursor-pointer data-[status=completed]:text-(--earned) data-[status=in_progress]:text-(--rose) data-[status=locked]:text-(--seal-muted)"
            :style="getNodeStyle(adventure.adventure_folder)"
            :data-status="displayStatus(adventure)"
            :title="
              [
                adventure.name,
                adventure.description,
                displayStatus(adventure) === 'locked'
                  ? getNodeHint(adventure)
                  : adventure.recommand_start,
              ]
                .filter(Boolean)
                .join('\n')
            "
            :disabled="starting || !['unlocked', 'completed'].includes(displayStatus(adventure))"
            @click="handleNodeClick(adventure)"
          >
            <span
              aria-hidden="true"
              class="relative grid size-[48px] shrink-0 place-items-center rounded-full border border-current bg-(--slip) group-enabled:group-hover:-translate-y-px group-data-[status=completed]:bg-(--seal-earned) group-data-[status=locked]:border-dashed group-data-[status=locked]:bg-(--seal-neutral) before:absolute before:inset-[3px] before:rounded-full before:border before:border-current group-data-[status=locked]:before:border-dashed"
            >
              <component
                :is="statusIcons[displayStatus(adventure)]"
                :size="21"
                :stroke-width="1.55"
              />
            </span>
            <strong
              class="line-clamp-2 text-[14px] leading-[1.35] text-(--ink) group-enabled:group-hover:text-(--rose)"
              >{{ adventure.name }}</strong
            >
            <span class="text-[11px] leading-tight">{{
              getStatusText(displayStatus(adventure))
            }}</span>
            <span
              v-if="adventure.description"
              class="line-clamp-2 text-[12px] leading-[1.4] text-(--muted)"
              >{{ adventure.description }}</span
            >
            <span
              v-if="displayStatus(adventure) === 'locked'"
              class="line-clamp-2 text-[11px] leading-[1.4] text-(--muted)"
              >{{ getNodeHint(adventure) }}</span
            >
            <span
              v-else-if="adventure.recommand_start"
              class="line-clamp-2 text-[11px] leading-[1.4] text-(--muted)"
              >{{ t("settings.adventurePanel.node.recommendStart")
              }}{{ adventure.recommand_start }}</span
            >
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useAdventureStore } from "@/stores/modules/adventure";
import type { AdventureInfo } from "@/api/services/adventure";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import {
  Bookmark,
  BookHeart,
  BookOpen,
  BookOpenCheck,
  LockKeyhole,
  Minus,
  Plus,
} from "@lucide/vue";
import { journalEdge } from "@/utils/journalEdge";
import { useRouter } from "vue-router";

interface Props {
  characterFolder: string;
}

const statusIcons = {
  locked: LockKeyhole,
  unlocked: BookOpen,
  completed: BookOpenCheck,
  in_progress: Bookmark,
};

const gameStore = useGameStore();
const uiStore = useUIStore();
const { t } = useI18n();

const props = defineProps<Props>();
const emit = defineEmits<{ close: [] }>();
const router = useRouter();
const starting = ref(false);
const adventureStore = useAdventureStore();

const loading = computed(() => adventureStore.loading);
const adventures = computed(() => adventureStore.sortedAdventures);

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
const COLUMN_WIDTH = 216;
const NODE_WIDTH = 172;
const NODE_HEIGHT = 166;
const NODE_GAP = 18;
const PADDING_X = 18;
const PADDING_Y = 20;
const SEAL_RADIUS = 24;

const parentsByFolder = computed(() => {
  const folders = new Set(adventures.value.map((item) => item.adventure_folder));
  return new Map(
    adventures.value.map((item) => {
      const parents = (item.unlock_conditions ?? []).flatMap((condition) => {
        const parent = condition.adventure_folder;
        return condition.type === "adventure_completed" &&
          parent &&
          parent !== item.adventure_folder &&
          folders.has(parent)
          ? [parent]
          : [];
      });
      return [item.adventure_folder, [...new Set(parents)]] as const;
    }),
  );
});

const adventureColumns = computed(() => {
  const depth = new Map<string, number>();
  const pending = new Map(parentsByFolder.value);
  while (pending.size) {
    const previous = pending.size;
    for (const [id, parents] of pending) {
      if (!parents.every((p) => depth.has(p))) continue;
      depth.set(
        id,
        parents.reduce((level, p) => Math.max(level, depth.get(p)! + 1), 0),
      );
      pending.delete(id);
    }
    if (previous === pending.size) break;
  }
  const columns: AdventureInfo[][] = [];
  for (const item of adventures.value) {
    const level = depth.get(item.adventure_folder) ?? 0;
    (columns[level] ??= []).push(item);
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

const connections = computed(() =>
  adventures.value.flatMap((item) => {
    const child = nodeLayouts.value.get(item.adventure_folder)!;
    return (parentsByFolder.value.get(item.adventure_folder) ?? []).map((folder) => {
      const parent = nodeLayouts.value.get(folder)!;
      return {
        key: JSON.stringify([folder, item.adventure_folder]),
        locked: displayStatus(item) === "locked",
        ...journalEdge(
          [parent.x + NODE_WIDTH / 2, parent.y + SEAL_RADIUS],
          [child.x + NODE_WIDTH / 2, child.y + SEAL_RADIUS],
          SEAL_RADIUS + 4,
        ),
      };
    });
  }),
);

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
    else if (cond.type === "adventure_completed") {
      const parent = adventures.value.find(
        (item) => item.adventure_folder === cond.adventure_folder,
      );
      hints.push(
        parent
          ? t("ui.affection.requiresStory", { name: parent.name })
          : t("settings.adventurePanel.unlock.prereqAdventure"),
      );
    } else if (cond.type === "achievement_unlocked")
      hints.push(t("settings.adventurePanel.unlock.achievement"));
  }
  return [...new Set(hints)].join(" · ");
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
