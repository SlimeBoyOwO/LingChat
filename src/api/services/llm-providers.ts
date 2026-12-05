import { invoke } from "@tauri-apps/api/core";

export interface LlmProviderConfig {
  id: string;
  label: string;
  provider: string;
  model: string;
  api_key: string;
  base_url: string;
  temperature: number | null;
  top_p: number | null;
  enable_thinking: boolean;
  reasoning_effort: string | null;
  fast_mode: boolean;
  /** 该模型是否支持原生多模态识图（勾选后用户发图直接走对话模型，不再旁白转述）。 */
  support_vision: boolean;
  /** 原生识图时是否压缩图片（默认 false：原图直发）。 */
  vision_compress: boolean;
  /** 压缩时图片最大边长（像素），超宽图等比缩放。 */
  vision_max_edge: number;
  /** 压缩时 JPEG 编码质量（0-100）。 */
  vision_jpeg_quality: number;
  /** 列表分组：llm 为大模型，media 为视觉和音频模型。 */
  category: LlmCategory;
  /** 是否支持原生音频输入（发送的音频直接交给该对话模型）。 */
  support_audio: boolean;
}

export type LlmCategory = "llm" | "media";

/** god_agent 为高级档；初级、中级未设置时依次跟随上一级。 */
export type LlmRole =
  "chat" | "translate" | "god_agent_basic" | "god_agent_medium" | "god_agent" | "vision" | "audio";

export type GodTier = "basic" | "medium" | "advanced";

export type LlmProvidersResponse = {
  providers: LlmProviderConfig[];
  god_agent_thinking: Record<GodTier, boolean>;
  codex_client_versions: Record<string, string>;
} & { [K in LlmRole as `${K}_provider_id`]: string | null };

export interface LlmModelInfo {
  id: string;
  display_name: string | null;
  context_length: number | null;
  supports_reasoning: boolean;
  supports_thinking_type: string | null;
  think_efforts: {
    valid_efforts: string[];
    default_effort: string | null;
  } | null;
}

export async function listLlmProviders(): Promise<LlmProvidersResponse> {
  return invoke("list_llm_providers");
}

export async function saveLlmProvider(
  provider: LlmProviderConfig,
  codexClientVersion?: string,
): Promise<void> {
  return invoke("save_llm_provider", { provider, codexClientVersion });
}

export async function deleteLlmProvider(id: string): Promise<void> {
  return invoke("delete_llm_provider", { id });
}

export async function setLlmRole(role: LlmRole, providerId: string | null): Promise<void> {
  return invoke("set_llm_role", { role, providerId });
}

export async function setGodAgentThinking(tier: GodTier, enabled: boolean): Promise<void> {
  return invoke("set_god_agent_thinking", { tier, enabled });
}

export async function listLlmModels(
  provider: LlmProviderConfig,
  codexClientVersion?: string,
): Promise<LlmModelInfo[]> {
  return invoke("list_llm_models", { provider, codexClientVersion });
}

/** 热切换 LLM —— 重建所有角色的 LLM 客户端，无需重启应用。 */
export async function switchLlm(): Promise<void> {
  return invoke("switch_llm");
}
