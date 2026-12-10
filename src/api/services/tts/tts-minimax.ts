import { Channel, invoke } from "@tauri-apps/api/core";

export interface MinimaxTtsConfig {
  api_key_configured: boolean;
  reuse_llm: boolean;
  api_url: string;
  model: string;
}

export interface MinimaxVoiceView {
  voice_id: string;
  name: string;
  /** system / voice_cloning / voice_generation */
  kind: string;
}

export interface MinimaxVoiceRecord {
  voice_id: string;
  name: string;
  created_at: string | null;
}

export interface MinimaxTtsProgress {
  phase: string;
}

export function getConfig(): Promise<MinimaxTtsConfig> {
  return invoke<MinimaxTtsConfig>("minimax_tts_get_config");
}

/** 账号可用音色：系统音色 + 克隆 / 生成音色（含尚未首次合成的本地复刻记录） */
export function listVoices(): Promise<MinimaxVoiceView[]> {
  return invoke<MinimaxVoiceView[]>("minimax_tts_list_voices");
}

/** 上传语音样本并复刻音色；onProgress 收到 uploading / cloning / done */
export function cloneVoice(
  voiceId: string,
  name: string,
  filePath: string,
  text: string,
  onProgress: (phase: string) => void,
): Promise<MinimaxVoiceRecord> {
  const channel = new Channel<MinimaxTtsProgress>();
  channel.onmessage = (event) => onProgress(event.phase);
  return invoke<MinimaxVoiceRecord>("minimax_tts_clone_voice", {
    voiceId,
    name,
    filePath,
    text,
    channel,
  });
}

/** voiceType 取 voice_cloning / voice_generation；系统音色不可删除 */
export function deleteVoice(voiceId: string, voiceType: string): Promise<void> {
  return invoke<void>("minimax_tts_delete_voice", { voiceId, voiceType });
}

export function synthesizePreview(voiceId: string, text: string): Promise<Uint8Array> {
  return invoke<Uint8Array>("minimax_tts_synthesize_preview", { voiceId, text });
}
