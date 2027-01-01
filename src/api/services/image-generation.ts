import { invoke } from "@tauri-apps/api/core";

export interface ImageGenerationSettings {
  provider: string;
  model: string;
  base_url: string;
  api_key: string;
  models_url: string;
  size: string;
  quality: string;
  codex_background: "auto" | "opaque" | "transparent";
  codex_output_format: string;
  codex_output_compression: number | null;
  codex_moderation: string;
  codex_input_fidelity: string;
  timeout_secs: number;
  novelai: NovelAiSettings;
}
/** 摄影 Agent 的拍摄配置，宽高覆盖 NovelAI 配置。 */
export interface PhotographySettings {
  prefix_tags: string;
  recent_window: number;
  width: number;
  height: number;
  use_references: boolean;
  use_screenshot: boolean;
}
export interface NovelAiSettings {
  api_key: string;
  base_url: string;
  models_url: string;
  frontend_url: string;
  width: number;
  height: number;
  steps: number;
  scale: number;
  sampler: string;
  seed: number | null;
  negative_prompt: string;
  strength: number;
  noise: number;
  transport: "auto" | "json" | "sse";
  parameters_json: string;
  reference_type: "character&style" | "character";
  reference_strength: number;
  reference_fidelity: number;
  cfg_rescale: number;
  skip_cfg_above_sigma: number | null;
  noise_schedule: string;
  sm: boolean;
  sm_dyn: boolean;
}
/** 单次背景生成的 NovelAI 参数覆盖；省略的字段沿用供应商配置。 */
export interface NovelAiGenerationParameters {
  width?: number | null;
  height?: number | null;
  steps?: number | null;
  scale?: number | null;
  sampler?: string | null;
  seed?: number | null;
  cfg_rescale?: number | null;
  skip_cfg_above_sigma?: number | null;
  noise_schedule?: string | null;
  sm?: boolean | null;
  sm_dyn?: boolean | null;
  strength?: number | null;
  noise?: number | null;
}
/** 单次背景生成的 Codex 参数覆盖；省略的字段沿用供应商配置。 */
export interface CodexGenerationParameters {
  size?: string | null;
  quality?: string | null;
  background?: "auto" | "opaque" | "transparent" | null;
  output_format?: string | null;
  output_compression?: number | null;
  moderation?: string | null;
  input_fidelity?: string | null;
}
export type ImageGenerationParameters =
  { novelai: NovelAiGenerationParameters } | { codex: CodexGenerationParameters };

export interface ImageProviderInfo {
  id: string;
  label: string;
  custom: boolean;
  protocol: "codex" | "openai" | "novelai";
}
export interface ImageModelCatalog {
  models: string[];
  source: string;
  warning: string;
  allow_automatic: boolean;
}
export interface GeneratedImage {
  path: string;
  model: string;
  provider: string;
  scene: { id: string; scene_name: string };
}
export interface ImageProfile {
  id: string;
  label: string;
  settings: ImageGenerationSettings;
}
export interface ImageProfileLibrary {
  profiles: ImageProfile[];
  active_id: string | null;
  photography: PhotographySettings;
}
export interface ImageProviderSettings {
  library: ImageProfileLibrary;
  providers: ImageProviderInfo[];
  defaults: ImageGenerationSettings;
}
export type ImageProfileChange =
  | { action: "save"; id: string | null; label: string; settings: ImageGenerationSettings }
  | { action: "select" | "delete"; id: string }
  | { action: "photography"; settings: PhotographySettings }
  | ({ action: "photo_references"; id: string } & Partial<
      Pick<NovelAiSettings, "reference_type" | "reference_strength" | "reference_fidelity">
    >);
export const getImageProviderSettings = () =>
  invoke<ImageProviderSettings>("get_image_provider_settings");
export const updateImageProviderSettings = (change: ImageProfileChange) =>
  invoke<ImageProfileLibrary>("update_image_provider_settings", { change });
export const listImageModels = (settings: ImageGenerationSettings, refresh = false) =>
  invoke<ImageModelCatalog>("list_image_generation_models", { settings, refresh });
export const generateImage = (
  prompt: string,
  name: string,
  applyBackground = false,
  referenceImage: string | null = null,
  negativePrompt: string | null = null,
  expectedProfileId?: string,
  parameters?: ImageGenerationParameters,
) =>
  invoke<GeneratedImage>("generate_image", {
    expectedProfileId,
    parameters,
    request: {
      prompt,
      name,
      apply_background: applyBackground,
      reference_image: referenceImage,
      negative_prompt: negativePrompt,
    },
  });
export interface AlbumPhoto {
  id: string;
  file: string;
  created_at: string;
  title: string;
  characters: { folder: string; name: string }[];
  scene_name: string;
  prompt: string;
  lines: { speaker: string; content: string }[];
  path: string;
}
export const listAlbum = () => invoke<AlbumPhoto[]>("album_list");
export const deleteAlbumPhoto = (id: string) => invoke<void>("album_delete", { id });
export const renameAlbumPhoto = (id: string, title: string) =>
  invoke<void>("album_rename", { id, title });
