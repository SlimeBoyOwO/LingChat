<template>
  <div class="flex items-center justify-center px-3 pt-2 pb-5 sm:px-6 sm:pt-4 sm:pb-7">
    <JournalBook
      class="achievement-book max-w-[1240px]"
      glass
      :title="$t('settings.achievement.title')"
      :icon="BookMarked"
      :stamp="Trophy"
      :progress-label="$t('settings.achievement.collection')"
      :completed="store.collectionProgress.unlocked"
      :total="store.collectionProgress.total"
      :page-label="currentPage?.name"
    >
      <template #index>
        <nav
          :aria-label="$t('settings.achievement.contents')"
          class="hidden flex-col gap-4 md:flex"
        >
          <div v-for="category in store.tree" :key="category.id" class="min-w-0">
            <button
              type="button"
              class="index-category flex w-full items-center gap-2 py-1.5 text-left text-sm font-bold hover:text-(--rose)"
              :aria-expanded="!collapsed.has(category.id)"
              @click="toggleCategory(category.id)"
            >
              <component
                :is="iconComponent(category.icon)"
                :size="15"
                class="shrink-0 text-(--accent-color)"
              />
              <span class="min-w-0 flex-1 break-words">{{ category.name }}</span>
              <ChevronRight
                :size="13"
                class="shrink-0 text-(--muted) transition-transform"
                :class="{ 'rotate-90': !collapsed.has(category.id) }"
              />
            </button>
            <div v-show="!collapsed.has(category.id)" class="mt-1 flex flex-col gap-0.5">
              <button
                v-for="page in category.pages"
                :key="page.id"
                type="button"
                class="index-entry flex items-center gap-2 rounded-r-sm border-l-2 border-transparent px-2.5 py-2 text-left text-sm text-(--muted) hover:text-(--rose) aria-[current=page]:border-(--rose) aria-[current=page]:bg-(--slip) aria-[current=page]:font-[650] aria-[current=page]:text-(--rose) aria-[current=page]:shadow-[0_1px_2px_#2f334016]"
                :aria-current="page.id === currentPage?.id ? 'page' : undefined"
                :title="page.name"
                @click="selectPage(page.id)"
              >
                <component :is="iconComponent(page.icon)" :size="14" class="shrink-0" />
                <span class="flex-1 truncate">{{ page.name }}</span>
                <span v-if="page.achievements.length" class="shrink-0 text-xs tabular-nums">
                  {{ unlockedCount(page) }}/{{ page.achievements.length }}
                </span>
              </button>
            </div>
          </div>
        </nav>

        <label
          v-if="allPages.length"
          class="mt-2 flex items-center gap-2 border-t border-(--rule) pt-2 text-sm md:hidden"
        >
          <span class="shrink-0 text-(--muted)">{{ $t("settings.achievement.contents") }}</span>
          <select
            class="min-w-0 flex-1 rounded-sm bg-(--note) px-2 py-1 font-semibold"
            :value="currentPage?.id"
            @change="selectPage(($event.target as HTMLSelectElement).value)"
          >
            <optgroup v-for="category in store.tree" :key="category.id" :label="category.name">
              <option v-for="page in category.pages" :key="page.id" :value="page.id">
                {{ page.name }}
              </option>
            </optgroup>
          </select>
        </label>
      </template>
      <header
        v-if="currentPage"
        class="page-heading relative mx-4 flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-(--rule) pt-3 pb-2 after:absolute after:-bottom-px after:left-0 after:w-[42px] after:border-b-2 after:border-(--rose) md:mx-7 md:pt-6 md:pb-3"
      >
        <component
          :is="iconComponent(currentPage.icon)"
          :size="19"
          class="shrink-0 text-(--rose)"
        />
        <h3 class="min-w-0 flex-1 text-lg font-bold break-words md:text-2xl">
          {{ currentPage.name }}
        </h3>
        <span
          v-if="currentPage.achievements.length"
          class="text-xs whitespace-nowrap text-(--muted)"
        >
          {{ $t("settings.achievement.unlocked") }}
          <b class="ml-1 text-(--earned) tabular-nums"
            >{{ unlockedCount(currentPage) }} / {{ currentPage.achievements.length }}</b
          >
        </span>
        <button
          v-if="isDev && currentPage.achievements.length"
          type="button"
          class="rounded p-1 text-(--muted) hover:text-(--rose)"
          :aria-label="$t('settings.achievement.resetPage')"
          :title="$t('settings.achievement.resetPage')"
          @click="resetCurrentPage"
        >
          <RotateCcw :size="14" />
        </button>
      </header>

      <div
        :key="currentPage?.id"
        ref="sheet"
        class="journal-rules min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] overflow-auto overscroll-contain p-3 md:px-6 md:py-4"
      >
        <div
          v-if="!currentPage?.achievements.length"
          class="flex h-full min-h-24 flex-col items-center justify-center gap-3 text-center text-sm text-(--muted)"
        >
          <BookOpen :size="30" :stroke-width="1.4" aria-hidden="true" />
          <p>{{ $t("settings.achievement.emptyPage") }}</p>
        </div>

        <!-- 图布局 -->
        <div
          v-else-if="isGraph"
          class="relative mx-auto"
          :style="{ width: graphSize.width + 'px', height: graphSize.height + 'px' }"
        >
          <svg
            class="pointer-events-none absolute inset-0"
            aria-hidden="true"
            :width="graphSize.width"
            :height="graphSize.height"
          >
            <g
              v-for="edge in graphEdges"
              :key="edge.key"
              class="text-(--pencil)"
              :style="edge.done ? { color: edge.color } : undefined"
            >
              <path
                :d="edge.d"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                :stroke-dasharray="edge.done ? undefined : '3 5'"
              />
              <circle
                v-for="(pt, i) in edge.ends"
                :key="i"
                :cx="pt[0]"
                :cy="pt[1]"
                r="2.5"
                fill="currentColor"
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
        <div v-else class="flex flex-wrap gap-x-5 gap-y-7 px-2 py-5 md:gap-x-8">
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
    </JournalBook>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { BookMarked, BookOpen, ChevronRight, RotateCcw, Trophy } from "@lucide/vue";
import {
  achievementKind,
  useAchievementStore,
  type Achievement,
  type AchievementPage,
} from "@/stores/modules/ui/achievement";
import { resetAchievements } from "@/api/services/achievement";
import { clearVisitedScenes } from "@/composables/settings/useSceneLibrary";
import { ask } from "@tauri-apps/plugin-dialog";
import { i18n } from "@/locales";
import { journalEdge } from "@/utils/journalEdge";
import JournalBook from "@/components/ui/JournalBook.vue";
import AchievementNode from "./achievement/AchievementNode.vue";
import AchievementDetail from "./achievement/AchievementDetail.vue";
import { iconComponent } from "./achievement/icons";

const store = useAchievementStore();
const isDev = import.meta.env.DEV;

const collapsed = ref(new Set<string>());
const currentPageId = ref<string | null>(null);
const selectedId = ref<string | null>(null);
const sheet = ref<HTMLElement | null>(null);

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
const CELL_X = 128;
const CELL_Y = 100;
const NODE_HALF_W = 48;
const ICON_RADIUS = 27;
const EDGE_GAP = 4;
const PAD = 16;

const isGraph = computed(() => !!currentPage.value?.achievements.some((a) => a.pos));

const graphSize = computed(() => {
  const list = currentPage.value?.achievements ?? [];
  const cols = Math.max(0, ...list.map((a) => a.pos?.[0] ?? 0)) + 1;
  const rows = Math.max(0, ...list.map((a) => a.pos?.[1] ?? 0)) + 1;
  return {
    width: (cols - 1) * CELL_X + NODE_HALF_W * 2 + PAD * 2,
    height: (rows - 1) * CELL_Y + 98 + PAD * 2,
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

// 小窗口先露出当前页的首枚印章，余下分支可沿纸面滚动查看。
watch(
  sheet,
  (el) => {
    const first = currentPage.value?.achievements[0];
    if (!first?.pos || !el) return;
    const { left, top } = origin(first);
    if (top + 98 > el.clientHeight) el.scrollTop = top + ICON_RADIUS - el.clientHeight / 2;
    if (left + 2 * NODE_HALF_W > el.clientWidth)
      el.scrollLeft = left + NODE_HALF_W - el.clientWidth / 2;
  },
  { flush: "post" },
);

function edgePath(parent: Achievement, child: Achievement) {
  const from = origin(parent);
  const to = origin(child);
  return journalEdge(
    [from.left + NODE_HALF_W, from.top + ICON_RADIUS],
    [to.left + NODE_HALF_W, to.top + ICON_RADIUS],
    ICON_RADIUS + EDGE_GAP,
  );
}

// 连线取两端中等级更高的一方：进度与成就同为金色，只有挑战换成粉色
function edgeColor(a: Achievement, b: Achievement): string {
  const isChallenge = (x: Achievement) => achievementKind(x.type) === "challenge";
  return isChallenge(a) || isChallenge(b) ? "var(--challenge-ink)" : "var(--earned)";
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
          color: edgeColor(parent, child),
        },
      ];
    }),
  );
});

async function resetCurrentPage() {
  const page = currentPage.value;
  if (!page) return;
  const message = i18n.global.t("settings.achievement.resetConfirm");
  if (!(await ask(message))) return;
  try {
    await resetAchievements(page.achievements.map((a) => a.id));
    // 「不同场景」计数依赖前端去重记录，重置本页时一并清空
    if (page.id === "travel") clearVisitedScenes();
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
