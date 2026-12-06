<template>
  <div ref="rootRef">
    <!-- 工具包设置子页：原位替换列表 -->
    <ToolPackSubpage
      v-if="activeSubpage && activeDraft"
      :title="activeTitle"
      :show-reset="activeSubpage !== 'general'"
      @back="closeSubpage"
      @save="saveActive"
      @reset="resetActive"
    >
      <component :is="activePanel" v-if="activePanel" v-model="activeDraft" />
    </ToolPackSubpage>

    <div v-else class="space-y-6">
      <!-- Android 说明 -->
      <div v-if="android" class="stage-card px-4 py-3.5 md:px-5">
        <p class="text-sm font-medium">{{ t("ui.toolCalls.androidTitle") }}</p>
        <p class="mt-1 text-xs leading-relaxed text-(--muted)">
          {{ t("ui.toolCalls.androidSummary") }}
        </p>
        <p
          v-if="androidStatus"
          class="mt-2 text-xs"
          :class="androidStatus.ok ? 'text-(--improved)' : 'text-(--earned)'"
        >
          {{ androidStatus.text }}
        </p>
        <button type="button" class="stage-btn mt-3" @click="store.enableAndroidRecommended()">
          <Sparkles :size="15" />
          {{ t("ui.toolCalls.androidEnableRecommended") }}
        </button>
      </div>

      <!-- 搜索与全局操作 -->
      <div class="flex flex-col gap-2 sm:flex-row sm:items-center">
        <div class="relative min-w-0 flex-1">
          <Search
            :size="15"
            class="pointer-events-none absolute start-3 top-1/2 -translate-y-1/2 text-(--muted)"
          />
          <input
            v-model="searchQuery"
            type="text"
            :placeholder="t('ui.toolCalls.packageSearchPlaceholder')"
            class="stage-field py-2 ps-9 pe-9"
          />
          <button
            v-if="searchQuery"
            type="button"
            class="absolute end-1.5 top-1/2 grid size-6 -translate-y-1/2 place-items-center rounded-full text-(--muted) transition-colors hover:bg-white/10 hover:text-(--ink)"
            :aria-label="t('ui.toolCalls.clearSearch')"
            @click="searchQuery = ''"
          >
            <X :size="14" />
          </button>
        </div>
        <div class="flex items-center justify-between gap-3 sm:justify-end">
          <span class="text-xs text-(--muted)">
            {{ t("ui.toolCalls.enabledTotal", { count: store.totalEnabled }) }}
          </span>
          <button
            type="button"
            class="stage-btn text-red-300 hover:bg-red-400/15 hover:text-red-200"
            @click="disableAll"
          >
            <Ban :size="14" />
            {{ t("ui.toolCalls.disableAll") }}
          </button>
        </div>
      </div>

      <!-- 工具包列表 -->
      <div v-if="filteredPackages.length > 0" class="stage-list overflow-hidden">
        <ToolPackCard
          v-for="pack in filteredPackages"
          :key="pack.group"
          :group="pack.group"
          :title="groupTitle(pack.group)"
          :help="groupHelp(pack.group)"
          :tools="toolsFor(pack.group)"
          :supported="pack.supported"
          :expanded="expandedGroups.includes(pack.group)"
          :dangerous="DANGEROUS_GROUPS.has(pack.group)"
          :has-settings="PACKS_WITH_SETTINGS.has(pack.group)"
          :access-mode="store.settings.access_mode"
          :query="searchQuery"
          @toggle-expand="toggleExpand(pack.group)"
          @toggle-package="(enabled: boolean) => store.setPackage(pack.group, enabled)"
          @toggle-tool="
            (tool: string, enabled: boolean) => store.setTool(pack.group, tool, enabled)
          "
          @open-settings="openSubpage(pack.group)"
          @reset="resetPackage(pack.group)"
        />
      </div>
      <p
        v-else-if="!store.loading"
        class="rounded-xl border border-dashed border-(--rule) px-4 py-8 text-center text-sm text-(--muted)"
      >
        {{ t("ui.toolCalls.searchEmpty") }}
      </p>

      <!-- 其它高级设置 -->
      <button
        v-if="!searchQuery.trim()"
        type="button"
        class="stage-card stage-card-link flex w-full items-center gap-3 px-4 py-3.5 text-left md:px-5"
        @click="openSubpage('general')"
      >
        <span class="min-w-0 flex-1">
          <span class="block text-sm font-medium">{{ t("ui.toolCalls.globalSettingsTitle") }}</span>
          <span class="mt-1 block text-xs leading-relaxed text-(--muted)">
            {{ t("ui.toolCalls.globalSettingsHint") }}
          </span>
        </span>
        <ChevronRight :size="18" class="shrink-0 text-(--muted)" />
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch, type Component } from "vue";
import { useI18n } from "vue-i18n";
import { Ban, ChevronRight, Search, Sparkles, X } from "@lucide/vue";
import {
  toolDisplayName,
  type ToolGroupCatalog,
  type ToolSettings,
} from "@/api/services/tool-settings";
import { useToolSettingsStore } from "@/stores/modules/settings/tools";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useUIStore } from "@/stores/modules/ui/ui";
import { isAndroid } from "@/utils/platform";
import ToolPackCard from "@/components/settings/tools/ToolPackCard.vue";
import ToolPackSubpage from "@/components/settings/tools/ToolPackSubpage.vue";
import WebSearchPanel from "@/components/settings/tools/panels/WebSearchPanel.vue";
import MemoryPanel from "@/components/settings/tools/panels/MemoryPanel.vue";
import MediaPanel from "@/components/settings/tools/panels/MediaPanel.vue";
import GeneralPanel from "@/components/settings/tools/panels/GeneralPanel.vue";

const { t, te } = useI18n();
const store = useToolSettingsStore();
const dialogStore = useDialogStore();
const android = isAndroid();

const DANGEROUS_GROUPS = new Set(["file_ops", "command"]);
const PACKS_WITH_SETTINGS = new Set(["web_search", "memory", "media", "image_generation"]);
const PANELS: Record<string, Component> = {
  web_search: WebSearchPanel,
  memory: MemoryPanel,
  media: MediaPanel,
  general: GeneralPanel,
};

const rootRef = ref<HTMLElement>();
const searchQuery = ref("");
const expandedGroups = ref<string[]>([]);
const activeSubpage = ref<string | null>(null);

const packages = computed(() => store.orderedPackages);
const filteredPackages = computed(() => packages.value.filter((pack) => matchesSearch(pack)));

const androidStatus = computed(() => {
  const info = store.runtimeInfo;
  if (!info) return null;
  if (!info.modelConfigured) return { ok: false, text: t("ui.toolCalls.androidNoModel") };
  if (!info.nativeToolCallsSupported) {
    return { ok: false, text: t("ui.toolCalls.androidModelUnsupported") };
  }
  if (info.allowedTools.length === 0) return { ok: false, text: t("ui.toolCalls.androidNoTools") };
  return { ok: true, text: t("ui.toolCalls.androidReady", { count: info.allowedTools.length }) };
});

const activeDraft = computed<ToolSettings | null>({
  get: () => (activeSubpage.value ? (store.drafts[activeSubpage.value] ?? null) : null),
  set: (value) => {
    if (activeSubpage.value && value) store.drafts[activeSubpage.value] = value;
  },
});

const activePanel = computed<Component | null>(() =>
  activeSubpage.value ? (PANELS[activeSubpage.value] ?? null) : null,
);

const activeTitle = computed(() => {
  if (!activeSubpage.value) return "";
  return activeSubpage.value === "general"
    ? t("ui.toolCalls.globalSettingsTitle")
    : groupTitle(activeSubpage.value);
});

function groupTitle(group: string) {
  const key = `ui.toolCalls.nav.${group}`;
  return te(key) ? t(key) : t(`ui.toolCalls.groups.${group}`);
}

function groupHelp(group: string) {
  const key = `ui.toolCalls.groups.${group}`;
  return te(key) ? t(key) : "";
}

function toolsFor(group: string) {
  return store.packageTools(group).map((name) => ({
    name,
    checked: store.isToolChecked(group, name),
  }));
}

function matchesSearch(pack: ToolGroupCatalog) {
  const query = searchQuery.value.trim().toLowerCase();
  if (!query) return true;
  if (groupTitle(pack.group).toLowerCase().includes(query)) return true;
  return pack.tools.some(
    (tool) =>
      tool.toLowerCase().includes(query) || toolDisplayName(tool).toLowerCase().includes(query),
  );
}

function toggleExpand(group: string) {
  const index = expandedGroups.value.indexOf(group);
  if (index === -1) {
    expandedGroups.value.push(group);
  } else {
    expandedGroups.value.splice(index, 1);
  }
}

// 搜索命中工具时自动展开所属工具包
watch(searchQuery, (value) => {
  const query = value.trim().toLowerCase();
  if (!query) return;
  for (const pack of packages.value) {
    const hit = pack.tools.some(
      (tool) =>
        tool.toLowerCase().includes(query) || toolDisplayName(tool).toLowerCase().includes(query),
    );
    if (hit && !expandedGroups.value.includes(pack.group)) {
      expandedGroups.value.push(pack.group);
    }
  }
});

// 页面由外壳的正文区滚动，子页与列表切换时据此回到顶部或恢复列表位置
function scrollHost(): HTMLElement | null {
  let el = rootRef.value?.parentElement ?? null;
  while (el && !/(auto|scroll)/.test(getComputedStyle(el).overflowY)) el = el.parentElement;
  return el;
}
let listScrollTop = 0;

async function disableAll() {
  const approved = await dialogStore.confirm(
    t("ui.toolCalls.disableAllConfirmMessage"),
    t("ui.toolCalls.disableAllConfirmTitle"),
  );
  if (!approved) return;
  store.disableAll();
}

async function resetPackage(group: string) {
  const approved = await dialogStore.confirm(
    t("ui.toolCalls.resetPackageConfirmMessage"),
    t("ui.toolCalls.resetPackageConfirmTitle"),
  );
  if (!approved) return;
  store.resetPackage(group);
}

function openSubpage(group: string) {
  if (group === "image_generation") {
    useUIStore().openImageProviders();
    return;
  }
  const host = scrollHost();
  listScrollTop = host?.scrollTop ?? 0;
  store.openDraft(group);
  activeSubpage.value = group;
  void nextTick(() => host?.scrollTo({ top: 0 }));
}

function closeSubpage() {
  if (activeSubpage.value) store.closeDraft(activeSubpage.value);
  activeSubpage.value = null;
  void nextTick(() => scrollHost()?.scrollTo({ top: listScrollTop }));
}

async function saveActive() {
  if (!activeSubpage.value) return;
  const group = activeSubpage.value;
  await store.saveDraft(group);
  // 保存时前端会夹取数值范围，刷新草稿让界面与落盘值一致。
  store.openDraft(group);
}

async function resetActive() {
  if (!activeSubpage.value) return;
  const approved = await dialogStore.confirm(
    t("ui.toolCalls.resetPackageConfirmMessage"),
    t("ui.toolCalls.resetPackageConfirmTitle"),
  );
  if (!approved) return;
  store.resetPackage(activeSubpage.value);
  store.openDraft(activeSubpage.value);
}

onMounted(() => {
  void store.load();
});
</script>
