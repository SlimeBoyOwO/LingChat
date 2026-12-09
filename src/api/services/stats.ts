import { invoke } from "@tauri-apps/api/core";

/** 一条数值：定义 + 当前值（对应后端 StatEntry） */
export interface StatEntry {
  key: string;
  name: string;
  description: string;
  unit: string;
  min: number | null;
  max: number | null;
  default: number;
  value: number;
}

/** 数值定义（设置页编辑用，不含当前值） */
export type StatDefinition = Omit<StatEntry, "value">;

/** 当前会话的全部数值 */
export const getStats = (): Promise<StatEntry[]> => invoke<StatEntry[]>("get_stats");

/** 数值定义表 */
export const getStatDefinitions = (): Promise<StatDefinition[]> =>
  invoke<StatDefinition[]>("get_stat_definitions");

/** 保存数值定义表，返回保存后的全部数值 */
export const saveStatDefinitions = (definitions: StatDefinition[]): Promise<StatEntry[]> =>
  invoke<StatEntry[]>("save_stat_definitions", { definitions });
