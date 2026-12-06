<template>
  <!-- 视图：工具调用（设置已移至「高级设置 → 工具配置」，这里保留入口与调用提示） -->
  <div
    v-if="uiStore.scheduleView === 'tool_calls'"
    class="grid grid-cols-1 p-1 sm:grid-cols-1 lg:grid-cols-1"
  >
    <!-- 跳转高级设置 -->
    <div class="mb-6">
      <p class="mb-3 text-sm text-(--muted)">{{ $t("ui.toolCalls.settingsMovedHint") }}</p>
      <button type="button" class="stage-btn" @click="goToToolSettings">
        <Wrench :size="15" />
        {{ $t("ui.toolCalls.goToSettings") }}
      </button>
    </div>

    <!-- 调用提示（最近记录，最多 50 条） -->
    <div>
      <div class="mb-2 flex items-center justify-between">
        <h3 class="font-semibold">{{ $t("ui.toolCalls.historyTitle") }}</h3>
        <button
          v-if="recentToolCalls.length > 0"
          type="button"
          class="stage-btn px-2.5 py-1 text-xs"
          @click="clearToolCallRecords"
        >
          <Trash2 :size="14" />
          {{ $t("ui.toolCalls.clearHistory") }}
        </button>
      </div>
      <p v-if="recentToolCalls.length === 0" class="text-sm text-(--muted)">
        {{ $t("ui.toolCalls.historyEmpty") }}
      </p>
      <ul v-else class="space-y-2">
        <li
          v-for="(record, index) in recentToolCalls"
          :key="index"
          class="stage-card stage-card-link px-3 py-2 text-sm"
          @click="toggleExpand(index)"
        >
          <div class="flex items-center gap-3">
            <CheckCircle2 v-if="record.ok" :size="16" class="shrink-0 text-(--improved)" />
            <XCircle v-else :size="16" class="shrink-0 text-red-300" />
            <span class="shrink-0 text-(--muted) tabular-nums">{{ record.time }}</span>
            <span class="shrink-0 text-(--binding)">{{ toolLabel(record.tool) }}</span>
            <span class="truncate">{{
              record.ok ? displaySummary(record) : record.error || displaySummary(record)
            }}</span>
            <ChevronDown
              :size="14"
              class="ml-auto shrink-0 text-(--muted) transition-transform duration-200"
              :class="{ 'rotate-180': expandedIndex === index }"
            />
          </div>
          <!-- 展开详情：调用参数与返回结果 -->
          <div v-if="expandedIndex === index" class="mt-2 space-y-2 border-t border-(--rule) pt-2">
            <div>
              <p class="mb-1 text-xs text-(--muted)">{{ $t("ui.toolCalls.detailArgs") }}</p>
              <pre
                class="max-h-40 overflow-y-auto rounded bg-black/30 p-2 text-xs break-all whitespace-pre-wrap text-white/80"
                >{{ prettyJson(record.arguments) }}</pre>
            </div>
            <div>
              <p class="mb-1 text-xs text-(--muted)">{{ $t("ui.toolCalls.detailResult") }}</p>
              <pre
                class="max-h-60 overflow-y-auto rounded bg-black/30 p-2 text-xs break-all whitespace-pre-wrap text-white/80"
                >{{ prettyJson(record.result) }}</pre>
            </div>
          </div>
        </li>
      </ul>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import {
  recentToolCalls,
  clearToolCallRecords,
  toolDisplayName,
  type ToolCallRecord,
} from "@/api/services/tool-settings";
import { CheckCircle2, XCircle, Wrench, Trash2, ChevronDown } from "@lucide/vue";
import { i18n } from "@/locales";

const uiStore = useUIStore();

const toolLabel = toolDisplayName;

// 展开详情：同一时间只展开一条记录
const expandedIndex = ref<number | null>(null);

const toggleExpand = (index: number) => {
  expandedIndex.value = expandedIndex.value === index ? null : index;
};

// 无参工具的摘要会退化成 "{}"，显示为友好文案
const displaySummary = (record: ToolCallRecord) => {
  const summary = record.summary.trim();
  return summary === "{}" || summary === "" ? i18n.global.t("ui.toolCalls.noArgs") : record.summary;
};

// 尝试把 JSON 字符串格式化展示，失败则原样返回
const prettyJson = (raw: string) => {
  if (!raw) return "—";
  try {
    return JSON.stringify(JSON.parse(raw), null, 2);
  } catch {
    return raw;
  }
};

// 跳转到「高级设置 → 工具配置」子标签（打开设置面板会自动遮住日程弹窗）
const goToToolSettings = () => {
  uiStore.advanceTab = "tools";
  uiStore.setSettingsTab("advance");
  uiStore.toggleSettings(true);
};
</script>
