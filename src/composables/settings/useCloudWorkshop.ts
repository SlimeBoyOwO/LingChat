import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { openUrl } from "@tauri-apps/plugin-opener";
import { BookText, Cat, Clover, Plug } from "@lucide/vue";
import type { Component } from "vue";
import { fetchDiscussions, type Discussion } from "@/api/services/workshop";
import { unlockAchievement } from "@/api/services/achievement";

const ITEMS_PER_PAGE = 10;

const TAG_RAINBOW = [
  "#fca5a5", // 红
  "#fdba74", // 橙
  "#fde047", // 黄
  "#86efac", // 绿
  "#93c5fd", // 蓝
  "#a5b4fc", // 靛
  "#d8b4fe", // 紫
];

/** 展示分组：上游 Discussion 的细分分类归并为五类 */
export type WorkshopCategoryKey = "character" | "assets" | "scripts" | "plugins" | "other";

const CATEGORY_ORDER: WorkshopCategoryKey[] = [
  "character",
  "assets",
  "scripts",
  "plugins",
  "other",
];

const CATEGORY_COLORS: Record<WorkshopCategoryKey, string> = {
  character: "#79d9ff",
  assets: "#4ade80",
  scripts: "#a855f7",
  plugins: "#fbbf24",
  other: "#6b7280",
};

/** 上游分类名 → 展示分组，按关键词匹配，未命中的归入「其他」 */
export function getCategoryKey(name: string): WorkshopCategoryKey {
  const n = name.toLowerCase();
  if (n.includes("character") || n.includes("人物")) return "character";
  if (/assets|资源|音乐|背景|音效/.test(n)) return "assets";
  if (/scripts?|剧本|剧情/.test(n)) return "scripts";
  if (/plugins?|插件/.test(n)) return "plugins";
  return "other";
}

/** 分类名 → 主题色，用于分类标签与圆点 */
export function getCategoryColor(name: string): string {
  return CATEGORY_COLORS[getCategoryKey(name)];
}

/** 标签按固定彩虹序列循环取色 */
export function getTagColor(index: number): string {
  return TAG_RAINBOW[index % TAG_RAINBOW.length];
}

/** 分类角标图标，未匹配的分组不显示 */
export function getCornerIcon(name: string): Component | null {
  switch (getCategoryKey(name)) {
    case "character":
      return Cat;
    case "assets":
      return Clover;
    case "scripts":
      return BookText;
    case "plugins":
      return Plug;
    default:
      return null;
  }
}

/**
 * 云端创意工坊的列表数据与展示逻辑，设置页与主菜单独立页共用。
 * 每次调用独立一份状态；进入时拉取列表并解锁访问成就。
 */
export function useCloudWorkshop() {
  const { t } = useI18n();

  const discussions = ref<Discussion[]>([]);
  const loading = ref(true);
  const error = ref<string | null>(null);
  const selectedCategory = ref<WorkshopCategoryKey | null>(null);
  const currentPage = ref(1);
  const sortMode = ref<"hot" | "newest">("hot");

  /** 只列出当前数据中实际出现的分组，顺序固定 */
  const categories = computed(() => {
    const present = new Set(discussions.value.map((d) => getCategoryKey(d.category.name)));
    return CATEGORY_ORDER.filter((key) => present.has(key)).map((key) => ({
      key,
      label: t(`settings.workshop.categories.${key}`),
      color: CATEGORY_COLORS[key],
    }));
  });

  const hasAnyUpvoteData = computed(() => discussions.value.some((d) => d.has_upvotes));

  const sortedDiscussions = computed(() => {
    const arr = [...discussions.value];
    if (sortMode.value === "hot") {
      // 优先用真实 upvotes，没有则用 👍 表情数
      arr.sort((a, b) => {
        const aScore = a.has_upvotes ? a.upvotes : a.reactions_upvotes;
        const bScore = b.has_upvotes ? b.upvotes : b.reactions_upvotes;
        return bScore - aScore;
      });
    } else {
      arr.sort((a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime());
    }
    return arr;
  });

  const filteredDiscussions = computed(() => {
    if (!selectedCategory.value) return sortedDiscussions.value;
    return sortedDiscussions.value.filter(
      (d) => getCategoryKey(d.category.name) === selectedCategory.value,
    );
  });

  const totalPages = computed(() =>
    Math.max(1, Math.ceil(filteredDiscussions.value.length / ITEMS_PER_PAGE)),
  );

  const pagedDiscussions = computed(() => {
    const start = (currentPage.value - 1) * ITEMS_PER_PAGE;
    return filteredDiscussions.value.slice(start, start + ITEMS_PER_PAGE);
  });

  /** 点当前分类再次取消筛选 */
  function selectCategory(key: WorkshopCategoryKey) {
    selectedCategory.value = selectedCategory.value === key ? null : key;
  }

  /** 上游分类名 → 展示分组标签 */
  function getCategoryLabel(name: string): string {
    return t(`settings.workshop.categories.${getCategoryKey(name)}`);
  }

  watch(selectedCategory, () => {
    currentPage.value = 1;
  });
  watch(sortMode, () => {
    currentPage.value = 1;
  });

  /** 优先用描述，没有则从正文剥掉 Markdown 标记截断 */
  function getDisplayDescription(d: Discussion): string {
    if (d.description) return d.description;
    if (!d.body) return t("settings.workshop.noDesc");
    const plain = d.body
      .replace(/[#*`>\[\]()!|\\]/g, "")
      .replace(/\s+/g, " ")
      .trim();
    const max = 200;
    return plain.length <= max ? plain : plain.slice(0, max) + "...";
  }

  function formatTime(iso: string): string {
    const diff = Date.now() - new Date(iso).getTime();
    const mins = Math.floor(diff / 60000);
    if (mins < 1) return t("settings.workshop.time.justNow");
    if (mins < 60) return t("settings.workshop.time.minutesAgo", { n: mins });
    const hours = Math.floor(mins / 60);
    if (hours < 24) return t("settings.workshop.time.hoursAgo", { n: hours });
    const days = Math.floor(hours / 24);
    if (days < 30) return t("settings.workshop.time.daysAgo", { n: days });
    const months = Math.floor(days / 30);
    if (months < 12) return t("settings.workshop.time.monthsAgo", { n: months });
    return t("settings.workshop.time.yearsAgo", { n: Math.floor(months / 12) });
  }

  function openDiscussion(url: string) {
    openUrl(url);
  }

  async function load() {
    loading.value = true;
    error.value = null;
    try {
      discussions.value = await fetchDiscussions();
      currentPage.value = 1;
    } catch (e: unknown) {
      const err = e as { message?: string };
      error.value = typeof e === "string" ? e : err?.message || t("settings.workshop.loadFailed");
    } finally {
      loading.value = false;
    }
  }

  onMounted(() => {
    unlockAchievement("workshop_visit").catch(console.error);
    load();
  });

  return {
    discussions,
    loading,
    error,
    selectedCategory,
    currentPage,
    sortMode,
    categories,
    hasAnyUpvoteData,
    filteredDiscussions,
    totalPages,
    pagedDiscussions,
    selectCategory,
    getCategoryLabel,
    getDisplayDescription,
    formatTime,
    openDiscussion,
    load,
  };
}
