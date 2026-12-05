import { invoke } from "@tauri-apps/api/core";
import http from "../http";
import type { Character, CharacterSelectParams } from "../../types";
import type { WebInitData } from "./game-info";
import type {
  AvatarDisplayMode,
  Live2dImportResult,
  Live2dSettings,
  Live2dVariantAssets,
} from "@/types/live2d";
import { i18n } from "@/locales";

export const readCharacterReferenceAudio = (path: string) =>
  invoke<ArrayBuffer | number[]>("read_character_reference_audio", { path });

export const previewCharacterVoice = (
  roleId: number,
  settings: Record<string, unknown>,
  text: string,
  emotion: string,
) => invoke<ArrayBuffer | number[]>("preview_character_voice", { roleId, settings, text, emotion });

export interface CharacterAvatarSlot {
  emotion: string;
  path: string | null;
  fallback: boolean;
}

export interface CharacterCostumeSummary {
  name: string;
  preview: string | null;
  present: number;
  total: number;
  missing: string[];
}
export const listCharacterCostumes = (roleId: number, editId?: string) =>
  invoke<CharacterCostumeSummary[]>("list_character_costumes", { roleId, editId });

export const manageCharacterCostume = (
  roleId: number,
  action: "create" | "rename" | "remove",
  oldName: string,
  newName: string,
  settings: Record<string, unknown>,
  editId?: string,
) =>
  invoke<Record<string, any>>("manage_character_costume", {
    roleId,
    action,
    oldName,
    newName,
    settings,
    editId,
  });

export const listCharacterAvatars = (roleId: number, clothes: string, editId?: string) =>
  invoke<CharacterAvatarSlot[]>("list_character_avatars", { roleId, clothes, editId });

export const writeCharacterAvatar = (
  roleId: number,
  clothes: string,
  emotion: string,
  bytes: number[],
  editId?: string,
) => invoke<void>("write_character_avatar", { roleId, clothes, emotion, bytes, editId });

export const deleteCharacterAvatar = (
  roleId: number,
  clothes: string,
  emotion: string,
  editId?: string,
) => invoke<void>("delete_character_avatar", { roleId, clothes, emotion, editId });

interface CharacterSelectResponse {
  success: boolean;
  character: {
    id: number;
    title: string;
    folder_name: string;
  };
}

export interface CharacterPageResult {
  items: Character[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export const characterGetAll = async (
  page: number = 1,
  pageSize: number = 6,
): Promise<CharacterPageResult> => {
  try {
    const data = await invoke("get_character_list", { page, pageSize });
    return data as CharacterPageResult;
  } catch (error: any) {
    throw new Error(
      typeof error === "string" ? error : i18n.global.t("api.character.getListFailed"),
    );
  }
};

export const characterSelect = async (
  params: CharacterSelectParams,
): Promise<CharacterSelectResponse> => {
  try {
    const response = await http.post("/v1/chat/character/select_character", params);
    return response;
  } catch (error: any) {
    throw new Error(error.response?.data?.detail || i18n.global.t("api.character.selectFailed"));
  }
};

/** 切换角色并返回最新游戏初始化数据 */
export const selectCharacter = async (characterId: number): Promise<WebInitData> => {
  try {
    const data = await invoke<WebInitData>("select_character", { characterId });
    return data;
  } catch (error: any) {
    throw new Error(
      typeof error === "string" ? error : i18n.global.t("api.character.switchFailed"),
    );
  }
};

export interface RoleInfo {
  character_id: number;
  ai_name: string;
  ai_subtitle: string;
  thinking_message: string;
  scale: number;
  offset_x: number;
  offset_y: number;
  scale_p: number;
  offset_x_p: number;
  offset_y_p: number;
  bubble_top: number;
  bubble_left: number;
  clothes: object;
  clothes_name: string;
  avatar_mode?: AvatarDisplayMode | null;
  body_part: object;
  live2d?: Live2dSettings | null;
  avatar_mode_p?: AvatarDisplayMode | null;
  /** 桌宠无框模式：true = 隐藏圆形外框/半透明底/粒子并取消圆形裁剪 */
  pet_frameless?: boolean | null;
  character_folder: string;
}

export const getRoleInfo = async (roleId: number): Promise<RoleInfo> => {
  try {
    const data = await invoke("get_role_info", { roleId });
    console.log("获取角色信息成功", data);
    return data as RoleInfo;
  } catch (error: any) {
    console.error("获取游戏角色信息错误:", typeof error === "string" ? error : error.message);
    throw error;
  }
};

export const getRoleSettings = async (roleId: number): Promise<any> => {
  try {
    return await invoke("get_role_settings", { roleId });
  } catch (error: any) {
    throw new Error(
      typeof error === "string" ? error : i18n.global.t("api.character.getSettingsFailed"),
    );
  }
};

export const updateRoleSettings = async (roleId: number, settings: any): Promise<any> => {
  try {
    return await invoke("update_role_settings", { roleId, settings });
  } catch (error: any) {
    throw new Error(
      typeof error === "string" ? error : i18n.global.t("api.character.updateSettingsFailed"),
    );
  }
};

export interface CreatedCharacter {
  character_id: number;
  title: string;
  resource_folder: string;
}

export const createCharacter = (name: string, resourceFolder: string) =>
  invoke<CreatedCharacter>("create_character", { name, resourceFolder });

export interface SelectClothesResponse {
  success: boolean;
  message: string;
}

export const selectClothes = async (
  roleId: number,
  clothesName: string,
): Promise<SelectClothesResponse> => {
  try {
    const data = await invoke("select_clothes", { roleId, clothesName });
    console.log(data);
    return data as SelectClothesResponse;
  } catch (error: any) {
    throw new Error(
      typeof error === "string" ? error : i18n.global.t("api.character.selectClothesFailed"),
    );
  }
};

export const importLive2d = async (
  roleId: number,
  sourcePath: string,
  sourceKind: "directory" | "zip",
  editId?: string,
): Promise<Live2dImportResult> => {
  return invoke<Live2dImportResult>("import_live2d", { roleId, sourcePath, sourceKind, editId });
};

export const inspectLive2d = async (
  roleId: number,
  editId?: string,
): Promise<Live2dImportResult> => {
  return invoke<Live2dImportResult>("inspect_live2d", { roleId, editId });
};

export const getLive2dFilePath = async (
  roleId: number,
  filePath: string,
  editId?: string,
): Promise<string> => {
  return invoke<string>("get_live2d_file", { roleId, filePath, editId });
};

export const getLive2dVariantAssets = async (
  roleId: number,
  variantName: string,
  editId?: string,
): Promise<Live2dVariantAssets> => {
  return invoke<Live2dVariantAssets>("get_live2d_variant_assets", { roleId, variantName, editId });
};

/** 获取角色资源文件的绝对路径（供 convertFileSrc 使用） */
export const getCharacterFilePath = async (filePath: string): Promise<string> => {
  return invoke("get_character_file", { filePath });
};

export const getAvatarFile = async (
  characterFolder: string,
  clothesName: string,
  emotion = "头像",
): Promise<string> => {
  return invoke("get_avatar_file", { characterFolder, emotion, clothesName });
};

// ========== 角色删除 ==========

/**
 * 删除一个 main 类型角色。
 * @param roleId 要删除的角色 ID
 * @param deleteResourceFolder 是否同时删除物理资源目录 game_data/characters/{folder}
 */
export const deleteCharacter = async (
  roleId: number,
  deleteResourceFolder: boolean,
): Promise<void> => {
  try {
    await invoke("delete_character", {
      roleId,
      deleteResourceFolder,
    });
  } catch (error: any) {
    throw new Error(typeof error === "string" ? error : "删除角色失败");
  }
};

export const beginCharacterEdit = (roleId: number) =>
  invoke<{ edit_id: string; settings: Record<string, any> }>("begin_character_edit", { roleId });
export const discardCharacterEdit = (roleId: number, editId: string) =>
  invoke<void>("discard_character_edit", { roleId, editId });
export const commitCharacterEdit = (
  roleId: number,
  editId: string,
  settings: Record<string, any>,
  worldbookPatch?: { book: Worldbook | null },
) => invoke<void>("commit_character_edit", { roleId, editId, settings, worldbookPatch });

export type WorldbookKey = string | { type: "regex"; pattern: string; case_sensitive: boolean };
export interface WorldbookEntry {
  id: string;
  name: string | null;
  enabled: boolean;
  priority: number;
  activation: { type: "always" } | { type: "keyword"; keys: WorldbookKey[] };
  content: string;
}
export interface Worldbook {
  name: string | null;
  entries: WorldbookEntry[];
}
export interface WorldbookIssue {
  entry_index: number | null;
  key_index: number | null;
  message: string;
}
export interface WorldbookMatch {
  entry_index: number;
  id: string;
  status: "always" | "matched" | "disabled" | "empty_content" | "invalid" | "unmatched";
  matched_keys: number[];
}
export interface WorldbookPreview {
  issues: WorldbookIssue[];
  entries: WorldbookMatch[];
}
export const readCharacterWorldbook = (roleId: number, editId: string) =>
  invoke<Worldbook | null>("read_character_worldbook", { roleId, editId });
export const previewCharacterWorldbook = (book: Worldbook, input: string) =>
  invoke<WorldbookPreview>("preview_character_worldbook", { book, input });

/** 把角色的形象切回静态立绘（Live2D 模型文件缺失时的自动回退，会落盘） */
export const setRoleAvatarStatic = (roleId: number) =>
  invoke<void>("set_role_avatar_static", { roleId });
