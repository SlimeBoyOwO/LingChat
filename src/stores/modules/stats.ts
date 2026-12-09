import { defineStore } from "pinia";
import { getStats, type StatEntry } from "@/api/services/stats";

/**
 * 数值 store：当前会话的数值（定义 + 当前值）。
 *
 * 内容以后端为准：后端广播 stats:changed 时直接同步，打开面板时再拉一次兜底。
 */
export const useStatsStore = defineStore("stats", {
  state: () => ({
    entries: [] as StatEntry[],
  }),
  actions: {
    async refresh() {
      try {
        this.entries = await getStats();
      } catch (e) {
        console.warn("[Stats] 读取数值失败:", e);
      }
    },
    setEntries(entries: StatEntry[]) {
      this.entries = entries;
    },
  },
});
