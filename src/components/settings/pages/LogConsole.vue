<template>
  <!-- 日志已弹出到独立窗口：显示占位提示 -->
  <div
    v-if="!standalone && popped"
    class="glass-stage flex min-h-0 flex-1 flex-col items-center justify-center gap-3.5 rounded-xl border border-dashed border-(--rule) px-4 py-10 text-(--muted)"
  >
    <PictureInPicture2 :size="34" :stroke-width="1.5" />
    <p class="text-center text-sm leading-loose">{{ $t("settings.log.poppedOut") }}</p>
    <button type="button" class="stage-btn-primary" @click="popoutWindow">
      {{ $t("settings.log.focusLog") }}
    </button>
  </div>

  <div v-else class="glass-stage flex h-full min-h-0 flex-col text-(--ink)">
    <!-- 工具栏：等级筛选 + 计数与操作 -->
    <div class="mb-3 flex shrink-0 flex-wrap items-center justify-between gap-3">
      <div class="flex flex-wrap items-center gap-1.5">
        <button
          v-for="lvl in levels"
          :key="lvl.key"
          type="button"
          class="rounded-md border border-(--rule) px-2.5 py-1 text-[11px] font-semibold tracking-wide text-(--muted) transition-colors hover:text-(--ink) aria-pressed:border-(--lvl) aria-pressed:bg-(--lvl-bg) aria-pressed:text-(--lvl)"
          :style="{ '--lvl': lvl.color, '--lvl-bg': lvl.color + '22' }"
          :aria-pressed="isLevelVisible(lvl.key)"
          @click="toggleLevel(lvl.key)"
        >
          {{ lvl.label }}
        </button>
      </div>

      <div class="flex items-center gap-1">
        <span class="me-2 text-xs text-(--muted) tabular-nums"
          >{{ visibleCount }} / {{ logs.length }}</span
        >
        <button
          v-if="!standalone && canPopout"
          type="button"
          :class="ICON_BTN"
          :title="$t('settings.log.popout')"
          @click="popoutWindow"
        >
          <PictureInPicture2 :size="15" />
        </button>
        <button
          v-if="canPopout"
          type="button"
          :class="ICON_BTN"
          :aria-pressed="autoOpen"
          :title="$t('settings.log.autoOpen')"
          @click="toggleAutoOpen"
        >
          <Rocket :size="15" />
        </button>
        <button
          type="button"
          :class="ICON_BTN"
          :aria-pressed="autoScroll"
          :title="$t('settings.log.autoScroll')"
          @click="toggleAutoScroll"
        >
          <ArrowDown :size="15" />
        </button>
        <button
          type="button"
          :class="ICON_BTN"
          :aria-pressed="paused"
          :title="paused ? $t('settings.log.resume') : $t('settings.log.pause')"
          @click="paused = !paused"
        >
          <Pause v-if="!paused" :size="15" />
          <Play v-else :size="15" />
        </button>
        <button
          type="button"
          :class="[ICON_BTN, 'hover:bg-red-400/15 hover:text-red-300']"
          :title="$t('settings.log.clear')"
          @click="clearLogs"
        >
          <Trash2 :size="15" />
        </button>
      </div>
    </div>

    <!-- 日志区：终端式布局，元信息内联，长文本折行后占满整行 -->
    <div
      ref="logContainer"
      class="min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] overflow-x-hidden overflow-y-auto rounded-xl border border-(--rule) bg-black/45 px-3 py-3 font-['Cascadia_Code','Fira_Code','JetBrains_Mono','Consolas',monospace] text-[13px] leading-[1.7]"
      @scroll="handleScroll"
    >
      <p v-if="filteredLogs.length === 0" class="py-12 text-center text-sm text-(--muted)">
        {{ $t("settings.log.empty") }}
      </p>

      <div
        v-for="(entry, idx) in filteredLogs"
        :key="idx"
        class="rounded-sm py-px hover:bg-white/4"
        :class="{ 'py-0.5': uiStore.isNarrowScreen }"
      >
        <span class="mr-2.5 inline-block min-w-[88px] text-xs text-white/30 tabular-nums">{{
          entry.timestamp
        }}</span>
        <span
          class="mr-2.5 inline-block w-[38px] rounded-[3px] px-1 text-center text-[10px] leading-[18px] font-bold"
          :class="levelTagClass(entry.level)"
          >{{ entry.level }}</span
        >
        <span
          class="mr-2.5 inline text-xs wrap-anywhere text-white/40"
          :class="uiStore.isNarrowScreen ? 'after:content-none' : 'after:content-[\':\']'"
          >{{ entry.target }}</span
        >
        <span
          class="inline wrap-anywhere whitespace-pre-wrap text-white/85"
          :class="[messageTintClass(entry.level), { 'w-full': uiStore.isNarrowScreen }]"
          >{{ entry.message }}</span
        >
      </div>

      <p
        v-if="paused && pendingCount > 0"
        class="mt-3 border-t border-dashed border-(--earned)/30 pt-3 text-center text-sm text-(--earned)"
      >
        {{ $t("settings.log.paused", { count: pendingCount }) }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from "vue";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { useUIStore } from "@/stores/modules/ui/ui";
import { isAndroid } from "@/utils/platform";
import { Pause, Play, Trash2, ArrowDown, PictureInPicture2, Rocket } from "@lucide/vue";

// standalone=true 时渲染在独立日志窗口里（隐藏“弹出独立窗口”按钮）
const props = withDefaults(defineProps<{ standalone?: boolean }>(), { standalone: false });

const uiStore = useUIStore();

// 移动端（Android WebView）不支持多窗口，隐藏弹窗相关按钮
const canPopout = !isAndroid();

interface LogEntry {
  timestamp: string;
  level: string;
  target: string;
  message: string;
}

const levels = [
  { key: "ERROR", label: "ERRO", color: "#f44747" },
  { key: "WARN", label: "WARN", color: "#e5c07b" },
  { key: "INFO", label: "INFO", color: "#98c379" },
  { key: "DEBUG", label: "DEBG", color: "#61afef" },
  { key: "TRACE", label: "TRCE", color: "#c678dd" },
];

// 等级徽章 / 消息染色（静态类名，保证 Tailwind 能扫描到）
const LEVEL_TAG_CLASSES: Record<string, string> = {
  error: "text-[#f44747] bg-[rgba(244,71,71,0.14)]",
  warn: "text-[#e5c07b] bg-[rgba(229,192,123,0.12)]",
  info: "text-[#98c379] bg-[rgba(152,195,121,0.1)]",
  debug: "text-[#61afef] bg-[rgba(97,175,239,0.12)]",
  trace: "text-[#c678dd] bg-[rgba(198,120,221,0.1)]",
};
const MESSAGE_TINT_CLASSES: Record<string, string> = {
  error: "text-[#fca5a5]!",
  warn: "text-[#fde68a]!",
  trace: "text-[rgba(255,255,255,0.45)]!",
};
const levelTagClass = (level: string) => LEVEL_TAG_CLASSES[level.toLowerCase()] ?? "";
const messageTintClass = (level: string) => MESSAGE_TINT_CLASSES[level.toLowerCase()] ?? "";

// 工具栏图标按钮，aria-pressed 表示开关处于开启
const ICON_BTN = "stage-icon-btn aria-pressed:bg-(--slip) aria-pressed:text-(--stage-accent)";

const MAX_LOGS = 5000;
const AUTO_OPEN_KEY = "lingchat_log_window_auto_open";

const logs = ref<LogEntry[]>([]);
const visibleLevels = ref(new Set<string>(levels.map((l) => l.key)));
const paused = ref(false);
const pendingCount = ref(0);
const autoScroll = ref(true);
const autoOpen = ref(localStorage.getItem(AUTO_OPEN_KEY) === "1");
const popped = ref(false);
const logContainer = ref<HTMLElement | null>(null);
let unlisten: UnlistenFn | null = null;
let unlistenState: UnlistenFn | null = null;

const filteredLogs = computed(() =>
  logs.value.filter((e) => visibleLevels.value.has(e.level.toUpperCase())),
);
const visibleCount = computed(() => filteredLogs.value.length);

function isLevelVisible(key: string) {
  return visibleLevels.value.has(key);
}

function toggleLevel(key: string) {
  const next = new Set(visibleLevels.value);
  if (next.has(key)) {
    next.delete(key);
  } else {
    next.add(key);
  }
  visibleLevels.value = next;
}

function clearLogs() {
  logs.value = [];
  pendingCount.value = 0;
}

function scrollToBottom(force = false) {
  if (!force && !autoScroll.value) return;
  nextTick(() => {
    if (logContainer.value) {
      logContainer.value.scrollTop = logContainer.value.scrollHeight;
    }
  });
}

function toggleAutoScroll() {
  autoScroll.value = !autoScroll.value;
  if (autoScroll.value) {
    scrollToBottom(true);
  }
}

// 用户向上滚动时暂停自动滚动，回到底部时恢复
function handleScroll() {
  const el = logContainer.value;
  if (!el) return;
  const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
  autoScroll.value = atBottom;
}

// 弹出独立日志窗口（已存在则聚焦）
function popoutWindow() {
  invoke("open_log_window").catch((e) => console.error("[LogConsole] 打开日志窗口失败:", e));
}

// “启动时自动打开日志窗口”开关，持久化到 localStorage
function toggleAutoOpen() {
  autoOpen.value = !autoOpen.value;
  localStorage.setItem(AUTO_OPEN_KEY, autoOpen.value ? "1" : "0");
}

onMounted(async () => {
  // 设置页场景：查询独立日志窗口状态，已弹出则显示占位提示
  if (!props.standalone) {
    try {
      popped.value = await invoke<boolean>("is_log_window_open");
    } catch (e) {
      console.warn("[LogConsole] Failed to query log window state:", e);
    }
    unlistenState = await listen<boolean>("log-window:state", (event) => {
      popped.value = event.payload;
    });
  }

  // Fetch startup logs first
  try {
    const history = await invoke<LogEntry[]>("get_log_history");
    logs.value = history.slice(-MAX_LOGS);
    await nextTick();
    scrollToBottom(true);
  } catch (e) {
    console.warn("[LogConsole] Failed to fetch log history:", e);
  }

  // Then listen for live events
  unlisten = await listen<LogEntry>("log:entry", (event) => {
    if (paused.value) {
      pendingCount.value++;
    } else {
      logs.value.push(event.payload);
      if (logs.value.length > MAX_LOGS) {
        logs.value = logs.value.slice(-MAX_LOGS);
      }
      scrollToBottom();
    }
  });
});

onUnmounted(() => {
  unlisten?.();
  unlistenState?.();
});

watch(paused, (now) => {
  if (!now && pendingCount.value > 0) {
    pendingCount.value = 0;
    scrollToBottom();
  }
});
</script>
