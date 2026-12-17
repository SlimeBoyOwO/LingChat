/**
 * LLM 提供商预设（快速配置）。
 *
 * 新增/修改预设只需编辑本文件 —— 前端 `SettingsLlmProviders.vue` 会遍历本数组自动渲染
 * 出预设按钮，点击即可把表单字段填充为对应配置，无需改动组件代码。
 *
 * 开发者修改指南见：docs/llm-provider-presets.md
 *
 * 字段说明：
 * - key:      唯一标识（用作按钮的 key，需保持唯一）
 * - label:    按钮显示名
 * - provider: 提供商类型（如 openai / lmstudio，需与后端 provider 解析逻辑一致）
 * - model:    默认模型名（可为空字符串，用户后续可改）
 * - base_url: API 地址
 */
export interface LlmPreset {
  key: string;
  label: string;
  provider: string;
  model: string;
  base_url: string;
}

export const minimaxBaseUrl = "https://api.minimax.cn/anthropic/v1";

export const llmPresets: LlmPreset[] = [
  {
    key: "deepseek-flash",
    label: "DeepSeek V4.1 Flash",
    provider: "deepseek",
    model: "deepseek-flash",
    base_url: "https://api.deepseek.com",
  },
  {
    key: "deepseek-v4-pro",
    label: "DeepSeek V4 Pro",
    provider: "deepseek",
    model: "deepseek-v4-pro",
    base_url: "https://api.deepseek.com",
  },
  {
    key: "qwen-max",
    label: "通义千问 Max",
    provider: "openai",
    model: "qwen3.8-max",
    base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
  },
  {
    key: "qwen-plus",
    label: "通义千问 Plus",
    provider: "openai",
    model: "qwen3.7-plus",
    base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
  },
  {
    key: "qwen-flash",
    label: "通义千问 Flash",
    provider: "openai",
    model: "qwen3.8-flash",
    base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
  },
  {
    key: "kimi",
    label: "Kimi K2.6",
    provider: "openai",
    model: "kimi-k2.6",
    base_url: "https://api.moonshot.cn/v1",
  },
  {
    key: "zhipu-glm",
    label: "智谱 GLM",
    provider: "openai",
    model: "glm-4.7",
    base_url: "https://open.bigmodel.cn/api/paas/v4",
  },
  {
    key: "minimax",
    label: "MiniMax",
    provider: "minimax",
    model: "",
    base_url: minimaxBaseUrl,
  },
  {
    key: "ollama",
    label: "Ollama",
    provider: "openai",
    model: "",
    base_url: "http://localhost:11434/v1",
  },
  {
    key: "lmstudio",
    label: "LM Studio",
    provider: "lmstudio",
    model: "",
    base_url: "http://localhost:1234/v1",
  },
  {
    key: "codex",
    label: "OpenAI Codex",
    provider: "codex",
    model: "gpt-5.6-sol",
    base_url: "",
  },
];

/**
 * 提供商能力差异表：设置面板按能力渲染，不按提供商名字写分支。
 * 新增带特殊能力的提供商时在此登记一行即可，组件代码无需改动。
 * - modelDiscovery:      模型列表在线获取（而非手填模型名）
 * - discoveryRequiresKey: 获取模型前必须先填 API Key
 * - clearKeyOnSwitch:    切入/切出该提供商时清空 Key 与推理档位，避免跨提供商误用凭据
 */
export interface LlmProviderCapabilities {
  modelDiscovery: boolean;
  discoveryRequiresKey: boolean;
  clearKeyOnSwitch: boolean;
}

const defaultCapabilities: LlmProviderCapabilities = {
  modelDiscovery: false,
  discoveryRequiresKey: false,
  clearKeyOnSwitch: false,
};

const providerCapabilities: Record<string, Partial<LlmProviderCapabilities>> = {
  minimax: { modelDiscovery: true, discoveryRequiresKey: true, clearKeyOnSwitch: true },
};

export function capabilitiesFor(provider: string): LlmProviderCapabilities {
  return { ...defaultCapabilities, ...providerCapabilities[provider] };
}
