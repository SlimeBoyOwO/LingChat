import { reactive, ref } from "vue";
import { getEnvConfigSettings, saveEnvConfigSettings } from "@/api/services/config";
import { switchLlm } from "@/api/services/llm-providers";

export interface ConfigSetting {
  key: string;
  value: string;
  type: "bool" | "text" | "number";
  description: string;
}
export interface ConfigSubcategory {
  description: string;
  settings: ConfigSetting[];
}
export type ConfigTree = Record<string, { subcategories: Record<string, ConfigSubcategory> }>;

/**
 * 后端配置树在高级设置内共享：全部设置与游戏系统引用同一份设置项对象，
 * 一处修改另一处同步可见；baseline 记录最近一次加载或保存后的值，用于判断是否有未保存改动。
 */
export const configTree = ref<ConfigTree>({});
export const configLoading = ref(false);
export const configError = ref("");
const baseline = reactive<Record<string, string>>({});

function snapshot() {
  for (const category of Object.values(configTree.value))
    for (const sub of Object.values(category.subcategories))
      for (const s of sub.settings) baseline[s.key] = s.value;
}

export async function loadConfigTree() {
  configLoading.value = true;
  configError.value = "";
  try {
    configTree.value = (await getEnvConfigSettings()) as ConfigTree;
    snapshot();
  } catch (e) {
    configError.value = e instanceof Error ? e.message : String(e);
  } finally {
    configLoading.value = false;
  }
}

export function findSubcategory(category: string, sub: string): ConfigSubcategory | undefined {
  return configTree.value[category]?.subcategories[sub];
}

export function findSetting(key: string): ConfigSetting | undefined {
  for (const category of Object.values(configTree.value))
    for (const sub of Object.values(category.subcategories)) {
      const hit = sub.settings.find((s) => s.key === key);
      if (hit) return hit;
    }
}

export function isDirty(settings: ConfigSetting[] | undefined) {
  return !!settings?.some((s) => s.value !== baseline[s.key]);
}

/** 保存一组设置项后重新拉取配置树，以后端校正后的值为准；超时参数改动需要重建大模型客户端 */
export async function saveConfigSettings(settings: ConfigSetting[]): Promise<string> {
  const values = Object.fromEntries(settings.map((s) => [s.key, s.value]));
  const { message } = await saveEnvConfigSettings(values);
  if ("llm.timeout_secs" in values) await switchLlm();
  await loadConfigTree();
  return message;
}

/** 单项即时写入（如好感度总开关），同步内存中的配置树与基线 */
export async function saveConfigValue(key: string, value: string) {
  await saveEnvConfigSettings({ [key]: value });
  const setting = findSetting(key);
  if (setting) setting.value = value;
  baseline[key] = value;
}
