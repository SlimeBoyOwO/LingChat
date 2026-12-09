import { defineStore } from "pinia";
import { getInventory, useInventoryItem, type InventoryItem } from "@/api/services/inventory";

/**
 * 背包 store：当前会话的物品。
 *
 * 内容以后端为准：后端广播 inventory:changed 时直接同步，打开面板时再拉一次兜底。
 */
export const useInventoryStore = defineStore("inventory", {
  state: () => ({
    items: [] as InventoryItem[],
    /** 正在使用的物品名；为空表示空闲。 */
    using: "",
  }),
  getters: {
    total: (state) => state.items.reduce((sum, item) => sum + item.count, 0),
  },
  actions: {
    async refresh() {
      try {
        this.items = await getInventory();
      } catch (e) {
        console.warn("[Inventory] 读取背包失败:", e);
      }
    },
    setItems(items: InventoryItem[]) {
      this.items = items;
    },
    async use(name: string) {
      this.using = name;
      try {
        this.items = await useInventoryItem(name);
      } finally {
        this.using = "";
      }
    },
  },
});
