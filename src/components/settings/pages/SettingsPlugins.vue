<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit
      class="max-w-[1240px]"
      :pane="uiStore.isNarrowScreen ? (narrowView === 'menu' ? 'index' : 'main') : undefined"
      :title="selectedPlugin ? selectedPlugin.name : $t('settings.plugins.overview')"
      :subtitle="paneSubtitle"
    >
      <template #index>
        <h2 class="font-journal flex items-center gap-3 text-lg font-bold md:text-2xl">
          <Puzzle :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
          {{ $t("settings.plugins.title") }}
        </h2>

        <nav
          class="mt-5 flex flex-col gap-0.5 border-t border-(--rule) pt-3"
          :aria-label="$t('settings.plugins.title')"
        >
          <button
            type="button"
            class="stage-nav-item"
            :aria-current="!selectedPlugin ? 'page' : undefined"
            @click="openPlugin(null)"
          >
            <LayoutGrid :size="16" class="shrink-0" />
            <span class="truncate">{{ $t("settings.plugins.overview") }}</span>
          </button>

          <p
            v-if="plugins.length"
            class="px-3 pt-4 pb-1 text-[11px] tracking-widest text-(--muted)/70 tabular-nums"
          >
            {{ $t("settings.plugins.installed") }} · {{ plugins.length }}
          </p>
          <button
            v-for="plugin in plugins"
            :key="plugin.id"
            type="button"
            class="stage-nav-item"
            :aria-current="selectedPlugin?.id === plugin.id ? 'page' : undefined"
            :title="plugin.name"
            @click="openPlugin(plugin.id)"
          >
            <span class="size-2 shrink-0 rounded-full" :class="statusDot(plugin)" />
            <span class="truncate">{{ plugin.name }}</span>
          </button>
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

      <template #actions>
        <template v-if="selectedPlugin">
          <Toggle
            :checked="selectedPlugin.enabled"
            :disabled="!!selectedPlugin.error"
            @change="(v: boolean) => toggle(selectedPlugin!, v)"
          />
          <button
            type="button"
            class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-40"
            :title="$t('settings.plugins.delete')"
            :aria-label="$t('settings.plugins.delete')"
            :disabled="deleting"
            @click="removePlugin(selectedPlugin)"
          >
            <LoaderCircle v-if="deleting" :size="16" class="animate-spin" />
            <Trash2 v-else :size="16" />
          </button>
        </template>
        <button
          v-else
          type="button"
          class="stage-btn"
          :title="$t('settings.plugins.reloadHint')"
          :disabled="reloading"
          @click="handleReload"
        >
          <RotateCw :size="15" :class="{ 'animate-spin': reloading }" />
          {{ $t("settings.plugins.reload") }}
        </button>
      </template>

      <p
        v-if="error"
        class="mb-5 rounded-xl border border-red-400/30 bg-red-500/10 px-4 py-2.5 text-sm whitespace-pre-line text-red-200"
      >
        {{ error }}
      </p>

      <PluginDetailPanel
        v-if="selectedPlugin"
        ref="detail"
        :key="selectedPlugin.id"
        :plugin="selectedPlugin"
        @saved="load"
      />

      <!-- 插件总管 -->
      <div v-else class="space-y-7">
        <GlassSection
          :title="$t('settings.plugins.installed')"
          :desc="$t('settings.plugins.reloadHint')"
        >
          <p v-if="!plugins.length" class="px-6 py-10 text-center text-sm text-(--muted)">
            {{ $t("settings.plugins.empty") }}
          </p>
          <div
            v-for="plugin in plugins"
            :key="plugin.id"
            class="flex items-center gap-4 px-4 py-3.5 md:px-5"
          >
            <button
              type="button"
              class="group min-w-0 flex-1 text-left"
              @click="openPlugin(plugin.id)"
            >
              <span class="flex items-center gap-2 text-sm font-medium">
                <span class="size-2 shrink-0 rounded-full" :class="statusDot(plugin)" />
                <span class="truncate transition-colors group-hover:text-(--stage-accent)">
                  {{ plugin.name }}
                </span>
                <span class="shrink-0 text-xs text-(--muted) tabular-nums"
                  >v{{ plugin.version }}</span
                >
              </span>
              <span
                v-if="plugin.description"
                class="mt-1 line-clamp-2 text-xs leading-relaxed text-(--muted)"
              >
                {{ plugin.description }}
              </span>
              <!-- 声明的 WebSocket 连接（含实时状态） -->
              <span
                v-if="plugin.ws.length"
                class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1"
              >
                <span
                  v-for="conn in plugin.ws"
                  :key="conn.id"
                  class="flex items-center gap-1.5 text-[11px] text-(--muted)"
                  :title="wsModeLabel(conn.mode)"
                >
                  <span class="size-1.5 shrink-0 rounded-full" :class="wsStateDot(conn.state)" />
                  <span class="font-mono">{{ conn.id }}</span>
                  {{ wsStateLabel(conn.state) }}
                </span>
              </span>
              <span v-if="plugin.error" class="mt-1.5 block text-xs text-red-300">{{
                plugin.error
              }}</span>
              <!-- 启动阶段未能运行的原因（前置未就绪 / 启动入口失败，插件已被自动禁用） -->
              <span
                v-if="plugin.startup_error"
                class="mt-1.5 block text-xs whitespace-pre-line text-amber-300"
              >
                {{ formatPluginError(plugin.startup_error) }}
              </span>
            </button>
            <Toggle
              class="shrink-0"
              :checked="plugin.enabled"
              :disabled="!!plugin.error"
              @change="(v: boolean) => toggle(plugin, v)"
            />
          </div>
        </GlassSection>

        <GlassSection
          :title="$t('settings.plugins.import.title')"
          :desc="$t('settings.plugins.import.hint')"
        >
          <GlassRow :title="$t('settings.plugins.import.conflictPolicy')">
            <select
              v-model="conflictPolicy"
              class="stage-field w-auto py-2"
              :aria-label="$t('settings.plugins.import.conflictPolicy')"
            >
              <option value="overwrite">{{ $t("settings.plugins.import.policyOverwrite") }}</option>
              <option value="abort">{{ $t("settings.plugins.import.policyAbort") }}</option>
            </select>
          </GlassRow>
          <div class="px-4 py-3.5 md:px-5">
            <button type="button" class="stage-btn-primary" @click="handleImport">
              <PackageOpen :size="15" /> {{ $t("settings.plugins.import.button") }}
            </button>
          </div>
        </GlassSection>
      </div>
    </GlassSplit>

    <PluginArchiveProgress />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, useTemplateRef } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  ChevronLeft,
  LayoutGrid,
  LoaderCircle,
  PackageOpen,
  Puzzle,
  RotateCw,
  Trash2,
} from "@lucide/vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import GlassRow from "@/components/ui/GlassRow.vue";
import { Toggle } from "@/components/base";
import { i18n } from "@/locales";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import PluginArchiveProgress from "@/components/ui/PluginArchiveProgress.vue";
import { usePluginImport } from "@/composables/usePluginImport";
import PluginDetailPanel from "./plugins/PluginDetailPanel.vue";
import { formatPluginError, wsModeLabel, wsStateDot, wsStateLabel } from "./plugins/display";
import {
  deletePlugin,
  listPlugins,
  reloadPlugins,
  setPluginEnabled,
  type PluginConflictPolicy,
  type PluginInfo,
  type WsState,
} from "@/api/services/plugins";

const uiStore = useUIStore();
const dialogStore = useDialogStore();

const plugins = ref<PluginInfo[]>([]);
const error = ref("");
const reloading = ref(false);
const deleting = ref(false);
/** 当前选中的插件 id，null 为插件总管 */
const selectedId = ref<string | null>(null);
/** 窄屏下目录与正文分屏显示 */
const narrowView = ref<"menu" | "main">("menu");
const detail = useTemplateRef<InstanceType<typeof PluginDetailPanel>>("detail");

// 按 id 取当前列表里的对象：列表刷新后详情自动指向新对象；插件被删或重新扫描后消失则回到总管
const selectedPlugin = computed(() => plugins.value.find((p) => p.id === selectedId.value) ?? null);

const paneSubtitle = computed(() => {
  const plugin = selectedPlugin.value;
  if (!plugin) return i18n.global.t("settings.plugins.overviewDesc");
  return plugin.author ? `v${plugin.version} · ${plugin.author}` : `v${plugin.version}`;
});

/** 目录里的状态圆点：出错红、启动失败琥珀、启用绿、停用灰 */
const statusDot = (plugin: PluginInfo) =>
  plugin.error
    ? "bg-red-400"
    : plugin.startup_error
      ? "bg-amber-400"
      : plugin.enabled
        ? "bg-emerald-400"
        : "bg-white/25";

/** 切换目录项；当前插件配置有未保存改动时先确认 */
async function openPlugin(id: string | null) {
  if (id !== selectedId.value && detail.value && !(await detail.value.confirmDiscard())) return;
  selectedId.value = id;
  error.value = "";
  narrowView.value = "main";
}

/** 用弹窗而不是内联提示的错误码：都是「用户主动启用被拒」，需要解释该先做什么。 */
const DIALOG_ERROR_CODES = new Set([
  "PLUGIN_MISSING_DEPENDENCY",
  "PLUGIN_INACTIVE_DEPENDENCY",
  "PLUGIN_DEPENDENCY_CYCLE",
]);

/** 后端连接生命周期事件 → 前端连接状态。 */
const WS_EVENT_STATE: Record<string, WsState> = {
  connect: "connected",
  disconnect: "stopped",
  error: "error",
};

const load = async () => {
  try {
    plugins.value = await listPlugins();
  } catch (e) {
    error.value = String(e);
  }
};

/** 重新扫描插件目录：改过 manifest、或往 data/plugins 里换过文件时用，不用重启应用。 */
const handleReload = async () => {
  if (reloading.value) return;
  reloading.value = true;
  error.value = "";
  try {
    await reloadPlugins();
    await load();
  } catch (e) {
    error.value = String(e);
  } finally {
    reloading.value = false;
  }
};

const toggle = async (plugin: PluginInfo, enabled: boolean) => {
  if (plugin.error) return;
  // 禁用会移除插件角色并级联删除其存档/记忆（重启用不恢复），破坏性操作前确认。
  if (!enabled && plugin.resources.includes("characters")) {
    const ok = await dialogStore.confirm(
      i18n.global.t("settings.plugins.disableCharactersConfirm", { name: plugin.name }),
    );
    if (!ok) return;
  }
  try {
    await setPluginEnabled(plugin.id, enabled);
    // 重新拉一次列表：开关后的连接状态与启动错误都在 plugin_list 里
    await load();
  } catch (e) {
    const raw = String(e);
    // 前置插件没装 / 没启用 / 成环：用户主动启用被拒，弹窗说明该先做什么。
    // 其余错误仍走页面顶部的内联提示。
    if (DIALOG_ERROR_CODES.has(raw.split("|")[0])) {
      await dialogStore.alert(
        formatPluginError(raw),
        i18n.global.t("settings.plugins.enableFailedTitle"),
      );
    } else {
      error.value = raw;
    }
  }
};

const removePlugin = async (plugin: PluginInfo) => {
  if (deleting.value) return;
  const ok = await dialogStore.confirm(
    i18n.global.t("settings.plugins.deleteConfirm", { name: plugin.name }),
  );
  if (!ok) return;
  deleting.value = true;
  error.value = "";
  try {
    await deletePlugin(plugin.id);
    selectedId.value = null;
    await load();
  } catch (e) {
    error.value = String(e);
  } finally {
    deleting.value = false;
  }
};

// ===== 压缩包导入 =====

const { pickAndImport } = usePluginImport();
const conflictPolicy = ref<PluginConflictPolicy>("overwrite");

const handleImport = async () => {
  await pickAndImport(conflictPolicy.value);
  // 导入对话框关闭后（成功、失败或取消）都重新拉一次列表。
  await load();
};

let unlistenAutoDisabled: UnlistenFn | null = null;
let unlistenWsState: UnlistenFn | null = null;

onMounted(async () => {
  load();
  // 后端自动禁用插件（启动入口失败 / 前置未就绪 / 循环依赖）时同步 UI：
  // 只改状态，让开关滑块自己动画关闭并显示原因；**不弹窗**——弹窗留给
  // 用户主动启用被拒的场景，否则「刚点开又被推回去」还会再弹一次。
  unlistenAutoDisabled = await listen<{ id: string; reason: string }>(
    "plugin:auto-disabled",
    (event) => {
      const target = plugins.value.find((p) => p.id === event.payload.id);
      if (!target) return;
      target.enabled = false;
      target.startup_error = event.payload.reason;
    },
  );
  // 连接建立/断开/出错时就地更新圆点：外部程序断开后不必重进插件页
  unlistenWsState = await listen<{ pluginId: string; connId: string; event: string }>(
    "plugin:ws-state",
    (event) => {
      const { pluginId, connId, event: name } = event.payload ?? {};
      const state = WS_EVENT_STATE[name];
      if (!state) return;
      const conn = plugins.value.find((p) => p.id === pluginId)?.ws.find((c) => c.id === connId);
      if (conn) conn.state = state;
    },
  );
});

onUnmounted(() => {
  unlistenAutoDisabled?.();
  unlistenAutoDisabled = null;
  unlistenWsState?.();
  unlistenWsState = null;
});
</script>
