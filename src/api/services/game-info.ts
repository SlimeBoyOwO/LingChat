import { invoke } from "@tauri-apps/api/core";
import type { AvatarDisplayMode, Live2dSettings } from "@/types/live2d";
import type { SceneInfo } from "./scene";
import type { AffectionVector, NegativeVector } from "@/stores/modules/game/state";

export interface CharacterSettings {
  ai_name: string;
  ai_subtitle: string;
  user_name: string;
  user_subtitle: string;
  /** 角色卡的默认初始好感度；数据库里已有该身份的覆写时以数据库为准 */
  initial_affection?: number | null;
  character_id: number | null;
  thinking_message: string;
  scale: number;
  offset_x: number;
  offset_y: number;
  scale_p: number;
  offset_x_p: number;
  offset_y_p: number;
  bubble_top: number;
  bubble_left: number;
  clothes: Record<string, any>;
  clothes_name: string;
  avatar_mode?: AvatarDisplayMode | null;
  body_part: Record<string, any>;
  live2d?: Live2dSettings | null;
  avatar_mode_p?: AvatarDisplayMode | null;
  /** 桌宠无框模式：true = 隐藏圆形外框/半透明底/粒子并取消圆形裁剪 */
  pet_frameless?: boolean | null;
  character_folder: string;
  /** 该角色对玩家的六维好感度（由角色目录 affection.yml 载入；未加载时为 null） */
  affection: AffectionVector | null;
  /** 负面六维（被冒犯/伤害时增加、安抚时减少；未加载时为 null） */
  negative: NegativeVector | null;
}

/// 前端用台词条目（对应 Rust GameLineInit）
export interface GameLineInit {
  content: string;
  attribute: string;
  sender_role_id: number | null;
  display_name: string | null;
  original_emotion: string | null;
  predicted_emotion: string | null;
  action_content: string | null;
  audio_file: string | null;
  perceived_role_ids: number[];
  /** 玩家消息序号（1-indexed），仅 sender_role_id == 0 的 user 行有值 */
  user_message_seq: number | null;
  /** 该轮生成的思考链（仅每轮最后一条 assistant 行有值） */
  thinking: string | null;
  /** 该台词的第二语言（日语）译文，供日文界面显示 */
  tts_content: string | null;
}

/** 「我的身份」精简信息（对应后端 `PlayerIdentityInit`），与角色卡的称呼字段分开 */
export interface PlayerIdentityInit {
  name: string;
  subtitle: string;
  prompt: string;
}

export interface WebInitData {
  character_settings: CharacterSettings;
  current_interact_role_id: number | null;
  onstage_roles_ids: number[];
  /** 在场角色的完整设定（含主角与非主角），用于初始化 gameRoles / presentRoleIds */
  onstage_roles: CharacterSettings[];
  background: string;
  background_effect: string;
  /** 天气层特效；与氛围层分开恢复 */
  weather_effect: string;
  background_music: string;
  current_scene_id: string | null;
  current_scene: SceneInfo | null;
  lines: GameLineInit[];
  scene_awareness_enabled: boolean;
  /** 上次会话的背景音乐曲目（session store 恢复） */
  last_bgm_track?: string | null;
  /** 上次会话背景音乐是否暂停 */
  last_bgm_paused?: boolean | null;
  /** 上次会话背景音乐播放模式 */
  last_bgm_mode?: string | null;
  /** 上次会话环境音轨道（JSON 字符串） */
  last_ambient_tracks?: string | null;
  /** 当前「我的身份」对应的玩家角色 id（null = 未选择，使用合成默认身份） */
  player_role_id?: number | null;
  player_identity?: PlayerIdentityInit;
  /** 本局绑定的存档 id（null = 还没开存档） */
  active_save_id?: number | null;
  /** 读档恢复时后端续跑的剧本显示名（null = 存档无剧本进度） */
  active_script?: string | null;
}

export const getGameInfo = async (): Promise<WebInitData> => {
  try {
    const data = await invoke<WebInitData>("init_game");
    console.log("获取初始化信息成功:", data);
    return data;
  } catch (error: any) {
    console.error("获取初始化信息错误:", typeof error === "string" ? error : error.message);
    throw error;
  }
};

export const reactivateTTS = async (): Promise<void> => {
  try {
    await invoke("reactivate_tts");
    console.log("成功重启TTS服务");
  } catch (error: any) {
    console.error("TTS服务重启错误:", typeof error === "string" ? error : error.message);
    throw error;
  }
};

export const clearTtsCache = async (): Promise<{
  success: boolean;
  message: string;
  deleted: number;
  failed: number;
  orphan_files_before?: number;
  orphan_size_before?: number;
}> => {
  try {
    const result = await invoke<{
      success: boolean;
      message: string;
      deleted: number;
      failed: number;
      orphan_files_before?: number;
      orphan_size_before?: number;
    }>("clear_tts_cache");
    console.log("清理TTS缓存成功:", result);
    return result;
  } catch (error: any) {
    console.error("清理TTS缓存错误:", typeof error === "string" ? error : error.message);
    throw error;
  }
};

/** 清理老旧语音缓存：删除 14 天前的语音文件 */
export const cleanOldTtsCache = async (): Promise<{
  success: boolean;
  message: string;
  deleted: number;
  failed: number;
}> => {
  try {
    const result = await invoke<{
      success: boolean;
      message: string;
      deleted: number;
      failed: number;
    }>("clean_old_tts_cache");
    console.log("清理老旧TTS缓存成功:", result);
    return result;
  } catch (error: any) {
    console.error("清理老旧TTS缓存错误:", typeof error === "string" ? error : error.message);
    throw error;
  }
};

/** 压缩旧版语音缓存：把 wav/flac 等非 Opus 音频转为 Ogg Opus，进度由 tts:compress 事件上报 */
export const compressTtsCache = async (): Promise<{
  success: boolean;
  message: string;
  total: number;
}> => {
  try {
    const result = await invoke<{
      success: boolean;
      message: string;
      total: number;
    }>("compress_tts_cache");
    console.log("压缩TTS缓存成功:", result);
    return result;
  } catch (error: any) {
    console.error("压缩TTS缓存错误:", typeof error === "string" ? error : error.message);
    throw error;
  }
};

export const getVoiceAudio = async (fileName: string): Promise<string> => {
  return await invoke<string>("get_voice_audio", { fileName });
};
