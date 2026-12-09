import { invoke } from "@tauri-apps/api/core";

/** 背包里的一件物品（对应后端 InventoryItem） */
export interface InventoryItem {
  name: string;
  description: string;
  count: number;
}

/** 当前会话背包里的全部物品 */
export const getInventory = (): Promise<InventoryItem[]> =>
  invoke<InventoryItem[]>("get_inventory");

/** 使用一件物品：扣掉一个并拉起一轮 AI 回复，返回使用后的背包 */
export const useInventoryItem = (name: string): Promise<InventoryItem[]> =>
  invoke<InventoryItem[]>("use_inventory_item", { name });
