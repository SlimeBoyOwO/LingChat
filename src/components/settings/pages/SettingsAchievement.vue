<template>
  <MenuPage>
    <MenuItem :title="$t('settings.achievement.title')">
      <template #header>
        <Award :size="20" />
      </template>
      <div class="flex min-h-[480px] flex-col gap-4 md:flex-row">
        <!-- 左侧分类树 -->
        <nav class="flex shrink-0 flex-col gap-1 md:w-52">
          <div v-for="category in store.tree" :key="category.id">
            <button
              type="button"
              class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-sm font-semibold text-white/90 hover:bg-white/10"
              @click="toggleCategory(category.id)"
            >
              <ChevronRight
                :size="14"
                class="transition-transform"
                :class="{ 'rotate-90': !collapsed.has(category.id) }"
              />
              <component :is="iconComponent(category.icon)" :size="16" />
              <span class="truncate">{{ category.name }}</span>
            </button>
            <div v-show="!collapsed.has(category.id)" class="ml-4 flex flex-col gap-0.5">
              <button
                v-for="page in category.pages"
                :key="page.id"
                type="button"
                class="flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm transition-colors"
                :class="
                  page.id === currentPage?.id
                    ? 'bg-white/20 text-cyan-200'
                    : 'text-white/75 hover:bg-white/10'
                "
                @click="selectPage(page.id)"
              >
                <component :is="iconComponent(page.icon)" :size="14" class="shrink-0" />
                <span class="flex-1 truncate">{{ page.name }}</span>
                <span v-if="page.achievements.length" class="font-mono text-[10px] text-white/50">
                  {{ unlockedCount(page) }}/{{ page.achievements.length }}
                </span>
              </button>
            </div>
          </div>
        </nav>

        <!-- 右侧当前页 -->
        <div
          class="relative flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-white/10 bg-black/25"
        >
          <div class="flex items-center justify-between border-b border-white/10 px-4 py-2">
            <h3 class="text-base font-semibold">{{ currentPage?.name }}</h3>
            <button
              v-if="isDev && currentPage?.achievements.length"
              type="button"
              class="flex items-center gap-1 rounded-md px-2 py-1 text-xs text-white/70 hover:bg-white/10 hover:text-white"
              @click="resetCurrentPage"
            >
              <RotateCcw :size="14" />
              {{ $t("settings.achievement.resetPage") }}
            </button>
          </div>

          <div class="min-h-0 flex-1 overflow-auto p-4">
            <p
              v-if="!currentPage?.achievements.length"
              class="py-16 text-center text-sm text-white/50"
            >
              {{ $t("settings.achievement.emptyPage") }}
            </p>

            <!-- 图布局 -->
            <div
              v-else-if="isGraph"
              class="relative mx-auto"
              :style="{ width: graphSize.width + 'px', height: graphSize.height + 'px' }"
            >
              <svg
                class="pointer-events-none absolute inset-0"
                :width="graphSize.width"
                :height="graphSize.height"
              >
                <g v-for="edge in graphEdges" :key="edge.key" fill="none">
                  <path
                    :d="edge.d"
                    stroke="rgba(0,0,0,0.45)"
                    stroke-width="8"
                    stroke-linecap="round"
                  />
                  <path
                    :d="edge.d"
                    :stroke="edge.done ? 'rgba(110,231,183,0.85)' : 'rgba(255,255,255,0.3)'"
                    stroke-width="4"
                    stroke-linecap="round"
                  />
                  <path
                    :d="edge.d"
                    stroke="rgba(0,0,0,0.4)"
                    stroke-width="4"
                    stroke-dasharray="2 6"
                  />
                  <circle
                    v-for="(pt, i) in edge.ends"
                    :key="i"
                    :cx="pt[0]"
                    :cy="pt[1]"
                    r="3.5"
                    :fill="edge.done ? 'rgb(110,231,183)' : 'rgba(255,255,255,0.45)'"
                  />
                </g>
              </svg>
              <AchievementNode
                v-for="ach in currentPage.achievements"
                :key="ach.id"
                class="absolute"
                :style="nodeStyle(ach)"
                :achievement="ach"
                :selected="ach.id === selectedId"
                @select="selectedId = ach.id"
              />
            </div>

            <!-- 图标列表 -->
            <div v-else class="flex flex-wrap gap-4">
              <AchievementNode
                v-for="ach in currentPage.achievements"
                :key="ach.id"
                :achievement="ach"
                :selected="ach.id === selectedId"
                @select="selectedId = ach.id"
              />
            </div>
          </div>

          <AchievementDetail
            v-if="selectedAchievement"
            :achievement="selectedAchievement"
            @close="selectedId = null"
          />
        </div>
      </div>
    </MenuItem>
  </MenuPage>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { Award, ChevronRight, RotateCcw } from "@lucide/vue";
import { MenuPage, MenuItem } from "../../ui";
import {
  useAchievementStore,
  type Achievement,
  type AchievementPage,
} from "@/stores/modules/ui/achievement";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { resetAchievements } from "@/api/services/achievement";
import { i18n } from "@/locales";
import AchievementNode from "./achievement/AchievementNode.vue";
import AchievementDetail from "./achievement/AchievementDetail.vue";
import { iconComponent } from "./achievement/icons";

const store = useAchievementStore();
const dialogStore = useDialogStore();
const isDev = import.meta.env.DEV;

const collapsed = ref(new Set<string>());
const currentPageId = ref<string | null>(null);
const selectedId = ref<string | null>(null);

const allPages = computed(() => store.tree.flatMap((c) => c.pages));
const currentPage = computed(
  () => allPages.value.find((p) => p.id === currentPageId.value) ?? allPages.value[0],
);
const selectedAchievement = computed(() =>
  selectedId.value ? store.findAchievement(selectedId.value) : undefined,
);

function toggleCategory(id: string) {
  const next = new Set(collapsed.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  collapsed.value = next;
}

function selectPage(id: string) {
  currentPageId.value = id;
  selectedId.value = null;
}

const unlockedCount = (page: AchievementPage) => page.achievements.filter((a) => a.unlocked).length;

// 图布局：节点按网格坐标绝对定位，连线在图标外缘之间以曲线相连
const CELL_X = 140;
const CELL_Y = 130;
const NODE_HALF_W = 48;
const ICON_CENTER_Y = 32;
const ICON_RADIUS = 32;
const EDGE_GAP = 6;
const PAD = 16;

const isGraph = computed(() => !!currentPage.value?.achievements.some((a) => a.pos));

const graphSize = computed(() => {
  const list = currentPage.value?.achievements ?? [];
  const cols = Math.max(0, ...list.map((a) => a.pos?.[0] ?? 0)) + 1;
  const rows = Math.max(0, ...list.map((a) => a.pos?.[1] ?? 0)) + 1;
  return {
    width: (cols - 1) * CELL_X + NODE_HALF_W * 2 + PAD * 2,
    height: (rows - 1) * CELL_Y + 110 + PAD * 2,
  };
});

const origin = (a: Achievement) => ({
  left: (a.pos?.[0] ?? 0) * CELL_X + PAD,
  top: (a.pos?.[1] ?? 0) * CELL_Y + PAD,
});

const nodeStyle = (a: Achievement) => {
  const { left, top } = origin(a);
  return { left: left + "px", top: top + "px" };
};

/** 子节点在右侧时从右缘连到左缘，否则从下缘连到上缘 */
function edgePath(parent: Achievement, child: Achievement) {
  const p = origin(parent);
  const c = origin(child);
  const px = p.left + NODE_HALF_W;
  const py = p.top + ICON_CENTER_Y;
  const cx = c.left + NODE_HALF_W;
  const cy = c.top + ICON_CENTER_Y;
  const r = ICON_RADIUS + EDGE_GAP;
  let start: [number, number];
  let end: [number, number];
  let d: string;
  if (cx > px) {
    start = [px + r, py];
    end = [cx - r, cy];
    const k = (end[0] - start[0]) / 2;
    d = `M ${start[0]} ${start[1]} C ${start[0] + k} ${start[1]}, ${end[0] - k} ${end[1]}, ${end[0]} ${end[1]}`;
  } else {
    const down = cy >= py ? 1 : -1;
    start = [px, py + r * down];
    end = [cx, cy - r * down];
    const k = (end[1] - start[1]) / 2;
    d = `M ${start[0]} ${start[1]} C ${start[0]} ${start[1] + k}, ${end[0]} ${end[1] - k}, ${end[0]} ${end[1]}`;
  }
  return { d, ends: [start, end] };
}

const graphEdges = computed(() => {
  const list = currentPage.value?.achievements ?? [];
  const byId = new Map(list.map((a) => [a.id, a]));
  return list.flatMap((child) =>
    (child.parents ?? []).flatMap((pid) => {
      const parent = byId.get(pid);
      if (!parent) return [];
      return [
        {
          key: `${pid}-${child.id}`,
          ...edgePath(parent, child),
          done: !!parent.unlocked && !!child.unlocked,
        },
      ];
    }),
  );
});

async function resetCurrentPage() {
  const page = currentPage.value;
  if (!page) return;
  if (!(await dialogStore.confirm(i18n.global.t("settings.achievement.resetConfirm")))) return;
  try {
    await resetAchievements(page.achievements.map((a) => a.id));
  } catch (error) {
    console.error("重置成就进度失败:", error);
  }
  selectedId.value = null;
  await store.fetchAchievements();
}

onMounted(() => {
  store.fetchAchievements();
});
</script>
