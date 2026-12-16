import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import http from "../http";
import type { MusicTrack } from "../../types";
import { ambientGetAll } from "./ambient";
import { toPlayableMediaUrl } from "@/utils/mediaUrl";
import { webmToWavPcm16Mono16k } from "@/utils/asrAudio";

export const musicGetAll = async (): Promise<MusicTrack[]> => {
  try {
    const data = await invoke("get_music_list");
    return data as MusicTrack[];
  } catch (error: any) {
    console.error("Failed to get music list:", typeof error === "string" ? error : error.message);
    throw error;
  }
};

export interface UploadMusicResult {
  actual_name: string;
  original_name: string;
  detected_kind: string;
  was_corrected: boolean;
}

export const musicUpload = async (
  path: string,
  fileName: string,
  category?: string,
): Promise<UploadMusicResult> => {
  try {
    return await invoke<UploadMusicResult>("upload_music", { path, fileName, category });
  } catch (error: any) {
    throw new Error(typeof error === "string" ? error : error.message || "Music upload failed");
  }
};

/** 列出所有音乐子分类（子文件夹名），供分类选项卡使用 */
export const musicListCategories = async (): Promise<string[]> => {
  try {
    const data = await invoke<string[]>("list_music_categories");
    return data || [];
  } catch (error: any) {
    console.error(
      "Failed to list music categories:",
      typeof error === "string" ? error : error.message,
    );
    return [];
  }
};

/** 新建一个音乐子分类（子文件夹） */
export const musicCreateCategory = async (name: string): Promise<void> => {
  await invoke("create_music_category", { name });
};

/** 删除一个音乐子分类，返回受影响数量 */
export const musicDeleteCategory = async (name: string, mode = "move"): Promise<number> => {
  const data = await invoke<number>("delete_music_category", { name, mode });
  return data ?? 0;
};

/** 打开音乐所在文件夹 */
export const openMusicFolder = async (): Promise<void> => {
  await invoke("open_music_folder");
};

export const musicDelete = async (url: string): Promise<void> => {
  try {
    await invoke("delete_music", { url });
  } catch (error: any) {
    throw new Error(typeof error === "string" ? error : error.message || "Music delete failed");
  }
};

export const setCurrentBackgroundMusic = async (music: string): Promise<void> => {
  await http.post("/v1/chat/back-music/select", { music });
};

/** 同步播放器状态，并保存下次启动时要恢复的设置。 */
export const saveBgmState = async (
  track: string,
  paused: boolean,
  mode: string,
  playback: [label: string, paused: boolean, playbackRate: number] | null,
): Promise<void> => {
  try {
    await invoke("save_bgm_state", { track, paused, mode, playback });
  } catch (error: any) {
    console.warn("持久化BGM状态失败（非致命）:", typeof error === "string" ? error : error.message);
  }
};

/** 音乐与环境音共用的设定：显示名别名、相对音量（0-100）、描述 */
export interface AudioMeta {
  alias: string;
  volume: number;
  description: string;
}

export const setAudioMeta = async (url: string, meta: AudioMeta): Promise<void> => {
  await invoke("set_audio_meta", { url, ...meta });
  await refreshAudioVolumeScale();
};

/** 各音频文件的相对音量（键为统一正斜杠的路径），供 BGM 与环境音播放层相乘 */
const audioVolumeScale = ref<Record<string, number>>({});
const normPath = (p: string) => p.replace(/\\/g, "/");

export const volumeScaleOf = (path: string | null | undefined): number =>
  path ? (audioVolumeScale.value[normPath(path)] ?? 100) / 100 : 1;

export const refreshAudioVolumeScale = async (): Promise<void> => {
  try {
    const [musics, ambients] = await Promise.all([musicGetAll(), ambientGetAll()]);
    audioVolumeScale.value = Object.fromEntries(
      [...musics, ...ambients]
        .filter((item) => item.volume !== undefined && item.volume !== 100)
        .map((item) => [normPath(item.url), item.volume!]),
    );
  } catch (error) {
    console.warn("加载音频相对音量失败:", error);
  }
};

const AUDIO_UPLOAD_LIMIT = 30 * 1024 * 1024;
const FALLBACK_CLIP_SECONDS = 90;

/** 让音频识别模型听一段音乐或环境音生成描述：整首转 16kHz 单声道发送，超限或被拒收时改发中段 90 秒 */
export const describeAudioTrack = async (
  path: string,
  name: string,
  kind: "music" | "ambient",
): Promise<string> => {
  const blob = await (await fetch(await toPlayableMediaUrl(path))).blob();
  const headers = {
    "x-name": btoa(
      Array.from(new TextEncoder().encode(name), (b) => String.fromCharCode(b)).join(""),
    ),
    "x-kind": kind,
  };
  const send = (wav: Uint8Array) => invoke<string>("describe_audio_track", wav, { headers });
  const wav = await webmToWavPcm16Mono16k(blob);
  if (wav.byteLength <= AUDIO_UPLOAD_LIMIT) {
    try {
      return await send(wav);
    } catch (error) {
      console.warn("整首识别失败，改发中段片段:", error);
    }
  }
  return send(await webmToWavPcm16Mono16k(blob, FALLBACK_CLIP_SECONDS));
};
