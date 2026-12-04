<template>
  <div class="flex items-center justify-center px-3 pt-2 pb-5 sm:px-6 sm:pt-4 sm:pb-7">
    <section
      :class="{ 'embedded-book': embedded }"
      class="achievement-book grid h-full max-h-[648px] min-h-0 w-full max-w-[1060px] grid-rows-[auto_minmax(0,1fr)] overflow-hidden md:grid-cols-[232px_minmax(0,1fr)] md:grid-rows-[minmax(0,1fr)] lg:grid-cols-[248px_minmax(0,1fr)]"
      :aria-label="$t('settings.achievement.title')"
    >
      <aside class="index-paper min-h-0 min-w-0 px-4 py-3 md:overflow-y-auto md:px-5 md:py-7">
        <div class="flex items-center justify-between gap-3 md:block">
          <h2
            class="journal-type flex items-center gap-2 text-lg font-bold tracking-wide md:text-xl"
          >
            <BookMarked :size="20" :stroke-width="1.6" class="shrink-0 text-(--binding)" />
            {{ $t("settings.achievement.title") }}
          </h2>
          <div v-if="totalCount" class="collection-slip">
            <div class="flex items-center justify-between gap-3">
              <div class="flex items-baseline gap-1.5 md:block">
                <p class="text-xs font-medium text-(--muted)">
                  {{ $t("settings.achievement.collection") }}
                </p>
                <p class="journal-type flex items-baseline gap-1.5 leading-none tabular-nums">
                  <strong class="text-2xl font-medium text-(--earned) md:text-[40px]">{{
                    totalUnlocked
                  }}</strong>
                  <span class="text-sm text-(--muted)">/ {{ totalCount }}</span>
                </p>
              </div>
              <span
                aria-hidden="true"
                class="collection-stamp hidden size-11 -rotate-12 place-items-center rounded-full md:grid"
              >
                <Trophy :size="23" :stroke-width="1.5" />
              </span>
            </div>
            <div
              aria-hidden="true"
              class="mt-2.5 hidden h-[3px] overflow-hidden rounded-full bg-(--rule) md:block"
            >
              <div
                class="h-full bg-(--earned)"
                :style="{ width: (100 * totalUnlocked) / totalCount + '%' }"
              ></div>
            </div>
          </div>
        </div>

        <nav
          :aria-label="$t('settings.achievement.contents')"
          class="hidden flex-col gap-4 md:flex"
        >
          <div v-for="category in store.tree" :key="category.id" class="min-w-0">
            <button
              type="button"
              class="index-category flex w-full items-center gap-2 py-1.5 text-left text-sm font-bold"
              :aria-expanded="!collapsed.has(category.id)"
              @click="toggleCategory(category.id)"
            >
              <component
                :is="iconComponent(category.icon)"
                :size="15"
                class="shrink-0 text-(--binding)"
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
                class="index-entry flex items-center gap-2 rounded-r-sm border-l-2 border-transparent px-2.5 py-2 text-left text-sm"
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
            class="min-w-0 flex-1 rounded-sm bg-(--paper) px-2 py-1 font-semibold"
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
      </aside>

      <section class="entries-paper flex min-h-0 min-w-0 flex-col" :aria-label="currentPage?.name">
        <header
          v-if="currentPage"
          class="page-heading mx-4 flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-(--rule) pt-3 pb-2 md:mx-7 md:pt-6 md:pb-3"
        >
          <component
            :is="iconComponent(currentPage.icon)"
            :size="19"
            class="shrink-0 text-(--rose)"
          />
          <h3 class="journal-type min-w-0 flex-1 text-lg font-bold break-words md:text-2xl">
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
          class="ruled-sheet min-h-0 flex-1 overflow-auto overscroll-contain p-3 md:px-6 md:py-4"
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
                :class="edge.done ? 'text-(--earned)' : 'text-(--pencil)'"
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
      </section>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { BookMarked, BookOpen, ChevronRight, RotateCcw, Trophy } from "@lucide/vue";
import {
  useAchievementStore,
  type Achievement,
  type AchievementPage,
} from "@/stores/modules/ui/achievement";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { resetAchievements } from "@/api/services/achievement";
import { ask } from "@tauri-apps/plugin-dialog";
import { i18n } from "@/locales";
import AchievementNode from "./achievement/AchievementNode.vue";
import AchievementDetail from "./achievement/AchievementDetail.vue";
import { iconComponent } from "./achievement/icons";

const props = defineProps<{ embedded?: boolean }>();
const store = useAchievementStore();
const dialogStore = useDialogStore();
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
const totalCount = computed(() =>
  allPages.value.reduce((sum, page) => sum + page.achievements.length, 0),
);
const totalUnlocked = computed(() =>
  allPages.value.reduce((sum, page) => sum + unlockedCount(page), 0),
);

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

/** 子节点在右侧时从右缘连到左缘，否则从下缘连到上缘 */
function edgePath(parent: Achievement, child: Achievement) {
  const p = origin(parent);
  const c = origin(child);
  const px = p.left + NODE_HALF_W;
  const py = p.top + ICON_RADIUS;
  const cx = c.left + NODE_HALF_W;
  const cy = c.top + ICON_RADIUS;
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
  const message = i18n.global.t("settings.achievement.resetConfirm");
  if (!(await (props.embedded ? ask(message) : dialogStore.confirm(message)))) return;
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

<style scoped>
.achievement-book {
  --ink: #343c42;
  --muted: #646961;
  --rose: #934d60;
  --earned: #416e65;
  --binding: #567879;
  --pencil: #a49b84;
  --rule: #d8d3c5;
  --paper: #fbf8ef;
  color-scheme: light;
  color: var(--ink);
  background: var(--paper);
  border: 1px solid #cbc7b9;
  border-radius: 5px 10px 10px 5px;
  box-shadow:
    0 3px #e5dfd0,
    0 4px #b9b5a5,
    0 6px #dcd6c7,
    0 8px var(--binding),
    0 16px 38px #10182350;
}
.achievement-book :deep(:focus-visible) {
  outline: 2px solid var(--binding);
  outline-offset: 2px;
}
.embedded-book {
  max-width: 1240px;
  max-height: none;
}
.journal-type {
  font-family: var(--font-app), Georgia, "Songti SC", SimSun, serif;
}
.index-paper {
  background-color: #e9eee7;
  background-image:
    linear-gradient(to left, #40574c13, transparent 12px),
    linear-gradient(#536f6a0c 1px, transparent 1px),
    linear-gradient(90deg, #536f6a0c 1px, transparent 1px);
  background-size:
    auto,
    15px 15px,
    15px 15px;
  border-inline-end: 1px solid var(--rule);
}
.collection-stamp {
  color: var(--earned);
  border: 1px dashed currentColor;
  outline: 1px solid currentColor;
  outline-offset: 2px;
}
.index-category:hover,
.index-entry:hover {
  color: var(--rose);
}
.index-entry {
  color: #52605b;
}
.index-entry[aria-current="page"] {
  color: var(--rose);
  font-weight: 650;
  border-color: var(--rose);
  background: #fffcf1dc;
  box-shadow: 0 1px 2px #394a3a16;
}
.entries-paper {
  background: linear-gradient(to right, #77664d0c, transparent 14px), var(--paper);
}
.page-heading {
  position: relative;
}
.page-heading::after {
  content: "";
  position: absolute;
  bottom: -1px;
  left: 0;
  width: 42px;
  border-bottom: 2px solid var(--rose);
}
.ruled-sheet {
  background-image: repeating-linear-gradient(transparent 0 27px, #8097ae26 27px 28px);
  background-attachment: local;
}
.index-paper,
.ruled-sheet {
  scrollbar-width: thin;
  scrollbar-color: #a5aaa0 transparent;
}
@media (min-width: 48rem) {
  .collection-slip {
    position: relative;
    margin: 1.7rem 0.2rem 1.4rem;
    padding: 14px 16px 12px;
    background: #fffdf5;
    box-shadow:
      0 1px 2px #3f4b3e30,
      1px 3px 7px #3f4b3e14;
    transform: rotate(-2deg);
  }
  .collection-slip::before {
    content: "";
    position: absolute;
    top: -7px;
    left: calc(50% - 28px);
    width: 56px;
    height: 14px;
    transform: rotate(4deg);
    background: repeating-linear-gradient(96deg, #ffffff30 0 2px, transparent 2px 4px), #ddc998bf;
  }
}
@media (max-width: 47.999rem) {
  .index-paper {
    border: 0;
    border-bottom: 1px solid var(--rule);
  }
}
</style>
