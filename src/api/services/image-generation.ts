import { invoke } from "@tauri-apps/api/core";

export interface ImageGenerationSettings {
  provider: string;
  model: string;
  base_url: string;
  api_key: string;
  models_url: string;
  size: string;
  quality: string;
  timeout_secs: number;
  novelai?: NovelAiSettings;
  photography?: PhotographySettings;
}
/** 摄影 Agent 的拍摄配置，宽高覆盖 NovelAI 配置。 */
export interface PhotographySettings {
  prefix_tags: string;
  recent_window: number;
  width: number;
  height: number;
  use_references: boolean;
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
}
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
export const listImageProviders = () =>
  invoke<ImageProviderInfo[]>("list_image_generation_providers");
export const listImageModels = (settings: ImageGenerationSettings, refresh = false) =>
  invoke<ImageModelCatalog>("list_image_generation_models", { settings, refresh });
export const saveImageSettings = (settings: ImageGenerationSettings) =>
  invoke<void>("save_image_generation_settings", { settings });
export const generateImage = (
  prompt: string,
  name: string,
  applyBackground = false,
  referenceImage: string | null = null,
  negativePrompt: string | null = null,
) =>
  invoke<GeneratedImage>("generate_image", {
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
  characters: { folder: string; name: string }[];
  scene_name: string;
  prompt: string;
  path: string;
}
export const listAlbum = () => invoke<AlbumPhoto[]>("album_list");
export const deleteAlbumPhoto = (id: string) => invoke<void>("album_delete", { id });
