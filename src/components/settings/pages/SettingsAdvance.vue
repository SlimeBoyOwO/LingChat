<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit
      class="max-w-[1240px]"
      :pane="uiStore.isNarrowScreen ? (narrowView === 'menu' ? 'index' : 'main') : undefined"
      :title="paneTitle"
      :subtitle="paneSubtitle"
      :fill="FILL_SECTIONS.has(section)"
    >
      <template #index>
        <h2 class="flex items-center gap-3 text-lg font-bold md:text-2xl">
          <Settings2 :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
          {{ $t("nav.advance") }}
        </h2>

        <nav
          class="mt-5 flex flex-col gap-0.5 border-t border-(--rule) pt-3"
          :aria-label="$t('nav.advance')"
        >
          <button
            v-for="item in SECTIONS"
            :key="item.key"
            type="button"
            class="stage-nav-item"
            :aria-current="section === item.key ? 'page' : undefined"
            @click="openSection(item.key)"
          >
            <component :is="item.icon" :size="16" class="shrink-0" />
            <span class="truncate">{{ $t(`advance.tabs.${item.key}`) }}</span>
          </button>

          <!-- 全部设置：分类作为二级目录 -->
          <button
            type="button"
            class="stage-nav-item aria-[current=true]:text-(--ink)"
            :aria-current="section === 'other' ? 'true' : undefined"
            @click="openSection('other')"
          >
            <SlidersHorizontal :size="16" class="shrink-0" />
            <span class="truncate">{{ $t("advance.tabs.other") }}</span>
          </button>
          <div v-show="section === 'other'" class="ms-5 border-s border-(--rule) ps-2">
            <div v-for="group in allGroups" :key="group.category" class="mb-1.5">
              <p class="px-3 pt-2 pb-1 text-[11px] tracking-widest text-(--muted)/70">
                {{ group.label }}
              </p>
              <button
                v-for="item in group.subs"
                :key="item.key"
                type="button"
                class="stage-nav-item py-2"
                :aria-current="isAllActive(group.category, item.key) ? 'page' : undefined"
                @click="openAll(group.category, item.key)"
              >
                <span class="truncate">{{ item.label }}</span>
              </button>
            </div>
          </div>
        </nav>
      </template>

      <template #lead>
        <button
          v-if="uiStore.isNarrowScreen"
          type="button"
          class="stage-icon-btn -ms-1"
          :aria-label="$t('common.back')"
          @click="narrowView = 'menu'"
        >
          <ChevronLeft :size="20" />
        </button>
      </template>

      <template v-if="section === 'tts' || section === 'llm'" #actions>
        <button
          type="button"
          class="stage-btn"
          :title="$t(section === 'llm' ? 'advance.llmGuideDesc' : 'advance.guideDesc')"
          @click="openGuide(section)"
        >
          <BookOpen :size="15" />
          {{ $t(section === "llm" ? "advance.llmGuide" : "advance.guide") }}
        </button>
      </template>
      <template v-else-if="editable" #actions>
        <span
          v-if="saveStatus.message || dirty"
          class="hidden max-w-60 truncate text-xs md:inline"
          :class="
            saveStatus.error
              ? 'text-red-300'
              : saveStatus.message
                ? 'text-(--improved)'
                : 'text-(--earned)'
          "
          :title="saveStatus.message"
        >
          {{ saveStatus.message || $t("advance.unsaved") }}
        </span>
        <button type="button" class="stage-btn-primary" :disabled="!dirty || saving" @click="save">
          <LoaderCircle v-if="saving" :size="15" class="animate-spin" />
          <Save v-else :size="15" />
          {{ $t("settings.advanceOther.saveButton") }}
        </button>
      </template>

      <SettingsLlmProviders v-if="section === 'llm'" />
      <SettingsTts v-else-if="section === 'tts'" />
      <SettingsAsr v-else-if="section === 'asr'" />
      <SettingsTools v-else-if="section === 'tools'" />
      <SettingsCast v-else-if="section === 'cast'" />
      <GameSystemPanel v-else-if="section === 'game'" :memory="memorySub" />
      <SettingsMemoryDebug v-else-if="section === 'memory'" />
      <SettingsAdvanceOther v-else :category="allSel.category" :subcategory="allSel.subcategory" />
    </GlassSplit>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch, type Component } from "vue";
import { useI18n } from "vue-i18n";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AudioLines,
  BookOpen,
  Cast,
  ChevronLeft,
  Cpu,
  Database,
  Gamepad2,
  LoaderCircle,
  Mic,
  Save,
  Settings2,
  SlidersHorizontal,
  Wrench,
} from "@lucide/vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import SettingsLlmProviders from "./SettingsLlmProviders.vue";
import SettingsTts from "./SettingsTts.vue";
import SettingsAsr from "./SettingsAsr.vue";
import SettingsTools from "./SettingsTools.vue";
import SettingsCast from "./SettingsCast.vue";
import SettingsMemoryDebug from "./SettingsMemoryDebug.vue";
import SettingsAdvanceOther, {
  UI_APPEARANCE_CATEGORY,
  UI_APPEARANCE_SUBS,
} from "./SettingsAdvanceOther.vue";
import GameSystemPanel from "../advance/GameSystemPanel.vue";
import {
  configTree,
  findSubcategory,
  isDirty,
  loadConfigTree,
  saveConfigSettings,
} from "../advance/configTree";

const uiStore = useUIStore();
const { t, te } = useI18n();

const SECTIONS: { key: string; icon: Component }[] = [
  { key: "llm", icon: Cpu },
  { key: "tts", icon: AudioLines },
  { key: "asr", icon: Mic },
  { key: "tools", icon: Wrench },
  { key: "cast", icon: Cast },
  { key: "game", icon: Gamepad2 },
  { key: "memory", icon: Database },
];
/** 自带分栏与滚动的页面，正文不再整体滚动 */
const FILL_SECTIONS = new Set(["llm", "memory"]);

// 当前分区放在 ui store，供「日程 → 工具调用」等入口直接跳转定位
const section = computed({
  get: () => uiStore.advanceTab,
  set: (key: string) => (uiStore.advanceTab = key),
});
/** 窄屏下目录与正文分屏显示 */
const narrowView = ref<"menu" | "main">("menu");
watch(section, () => (narrowView.value = "main"));

function openSection(key: string) {
  section.value = key;
  narrowView.value = "main";
}

// 后端配置树的分类与子类名为中文，按名称查界面词条，查不到时回退原文
const catLabel = (name: string) =>
  te(`settings.advanceOther.categories.${name}`)
    ? t(`settings.advanceOther.categories.${name}`)
    : name;
const subLabel = (name: string) =>
  te(`settings.advanceOther.subcategories.${name}`)
    ? t(`settings.advanceOther.subcategories.${name}`)
    : name;

const allSel = reactive({ category: UI_APPEARANCE_CATEGORY, subcategory: "interface" });
const allGroups = computed(() => [
  {
    category: UI_APPEARANCE_CATEGORY,
    label: t("settings.advanceOther.uiAppearance.title"),
    subs: UI_APPEARANCE_SUBS.map((key) => ({
      key,
      label: t(`settings.advanceOther.uiAppearance.${key}Label`),
    })),
  },
  ...Object.entries(configTree.value).map(([category, data]) => ({
    category,
    label: catLabel(category),
    subs: Object.keys(data.subcategories).map((key) => ({ key, label: subLabel(key) })),
  })),
]);
const isAllActive = (category: string, sub: string) =>
  section.value === "other" && allSel.category === category && allSel.subcategory === sub;

function openAll(category: string, sub: string) {
  allSel.category = category;
  allSel.subcategory = sub;
  saveStatus.message = "";
  openSection("other");
}

const paneTitle = computed(() => {
  if (section.value !== "other") return t(`advance.tabs.${section.value}`);
  return allSel.category === UI_APPEARANCE_CATEGORY
    ? t(`settings.advanceOther.uiAppearance.${allSel.subcategory}Label`)
    : subLabel(allSel.subcategory);
});
const paneSubtitle = computed(() => {
  if (section.value !== "other") return t(`advance.desc.${section.value}`);
  if (allSel.category === UI_APPEARANCE_CATEGORY)
    return t(`settings.advanceOther.uiAppearance.${allSel.subcategory}Desc`);
  const key = `settings.advanceOther.subcategoryDescs.${allSel.subcategory}`;
  return te(key) ? t(key) : (selectedSub.value?.description ?? "");
});

// 需要手动保存的设置组：全部设置中的后端子类，以及游戏系统里的记忆系统
const selectedSub = computed(() =>
  allSel.category === UI_APPEARANCE_CATEGORY
    ? undefined
    : findSubcategory(allSel.category, allSel.subcategory),
);
const memorySub = computed(() => findSubcategory("功能设置", "记忆系统"));
const editable = computed(() =>
  section.value === "game"
    ? memorySub.value
    : section.value === "other"
      ? selectedSub.value
      : undefined,
);
const dirty = computed(() => isDirty(editable.value?.settings));

const saving = ref(false);
const saveStatus = reactive({ message: "", error: false });
let statusTimer: ReturnType<typeof setTimeout> | null = null;

async function save() {
  const sub = editable.value;
  if (!sub || saving.value) return;
  saving.value = true;
  if (statusTimer) clearTimeout(statusTimer);
  try {
    saveStatus.message = await saveConfigSettings(sub.settings);
    saveStatus.error = false;
  } catch (error) {
    // 后端命令的错误是字符串
    saveStatus.message = t("settings.advanceOther.msg.error", {
      error: error instanceof Error ? error.message : String(error),
    });
    saveStatus.error = true;
  } finally {
    saving.value = false;
    statusTimer = setTimeout(() => (saveStatus.message = ""), 5000);
  }
}

// 内置官方教程（LingBlog）
const GUIDE_URLS: Record<string, string> = {
  tts: "https://slimeboyowo.github.io/LingBlog/blog/projects/ling-chat/develop/tts_guide",
  llm: "https://slimeboyowo.github.io/LingBlog/blog/projects/ling-chat/develop/llm_guide",
};
const openGuide = (key: string) => void openUrl(GUIDE_URLS[key]);

onMounted(loadConfigTree);
</script>
