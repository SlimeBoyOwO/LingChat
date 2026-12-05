import type { ImageProfile } from "@/api/services/image-generation";
import type { LlmCategory, LlmProviderConfig } from "@/api/services/llm-providers";

/** 模型管理右侧面板的内容：大模型编辑 / 测试，或生图供应商面板 */
export type ProviderPanel =
  | { kind: "edit"; provider: LlmProviderConfig | null; category: LlmCategory }
  | { kind: "test"; provider: LlmProviderConfig }
  | { kind: "image"; mode: "edit" | "test"; item: ImageProfile | null };

/** 面板内各滚动区共用的细滚动条样式 */
export const scrollAreaClass =
  "scrollbar-thin [scrollbar-color:var(--thumb)_transparent] overflow-y-auto overscroll-contain";
