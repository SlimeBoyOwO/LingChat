import type { ScriptEventType } from "@/types";
import { invoke, type Channel } from "@tauri-apps/api/core";
import type { AlbumPhoto } from "./image-generation";

/**
 * 导演 Agent 的后端接口（主聊天页右侧侧栏）。
 *
 * 只做 invoke 封装，不含业务逻辑。命令均为 director_*。
 */

// ============================================================
// DTO
// ============================================================

/** OpenAI 格式的工具调用（assistant 消息携带）。 */
export interface DirectorToolCall {
  id: string;
  type: string;
  function: { name: string; arguments: string };
}

/** 一条导演消息（user / assistant / tool）。 */
export interface DirectorMessage {
  /** 数据库 id；0 表示尚未落库（自由对话或本轮刚产生）。 */
  id: number;
  role: "user" | "assistant" | "tool" | "system";
  content: string;
  reasoning: string | null;
  toolCalls: DirectorToolCall[] | null;
  toolCallId: string | null;
  createdAt: string;
}

/** 侧栏打开 / 存档切换后拉取的整体状态。 */
export type DirectorSchedule =
  | { mode: "manual" }
  | { mode: "fixed"; interval: number; remaining: number }
  | { mode: "self_scheduled"; remaining: number | null };

export const setDirectorSchedule = (mode: DirectorSchedule["mode"], interval?: number) =>
  invoke<DirectorSchedule>("director_set_schedule", { mode, interval });

export interface DirectorState {
  schedule: DirectorSchedule;
  available: boolean;
  saveTitle: string | null;
  saveId: number | null;
  activeId: string | null;
  running: boolean;
  messages: DirectorMessage[];
  persistenceError: string | null;
}

/** 装配后的上下文统计。 */
export interface DirectorContextStats {
  systemChars: number;
  historyChars: number;
  messageCount: number;
  droppedMessages: number;
  truncated: boolean;
}

/** system 的分段视图。 */
export interface DirectorContextSection {
  /** persona / scene / roles / recent / scripts */
  key: string;
  title: string;
  content: string;
}

/** 一次请求的上下文快照。 */
export interface DirectorContext {
  source: "last_run" | "rebuilt";
  builtAt: string;
  provider: string | null;
  model: string | null;
  systemPrompt: string;
  sections: DirectorContextSection[];
  messages: {
    role: string;
    content: string | null;
    tool_calls?: DirectorToolCall[] | null;
    tool_call_id?: string | null;
  }[];
  stats: DirectorContextStats;
}

/** 后端流式事件（serde tag="type"，snake_case）。 */
export type DirectorAgentEvent =
  | {
      type: "stage";
      id: string;
      generation: number;
      phase: "prepare" | "play" | "release";
      step: number;
      events: (ScriptEventType | { type: "director_choices"; options: string[] })[];
      cancelled: boolean;
    }
  | { type: "schedule"; schedule: DirectorSchedule }
  | { type: "status"; content: string }
  | { type: "message_delta"; content: string }
  | { type: "reasoning"; content: string }
  | { type: "tool_call"; call_id: string; tool: string; args: Record<string, unknown> }
  | {
      type: "tool_result";
      call_id: string;
      tool: string;
      ok: boolean;
      output: string;
      error: string | null;
    }
  | { type: "done"; final_text: string; message_id: number }
  | { type: "error"; message: string };

// ============================================================
// 命令
// ============================================================

export const getDirectorState = () => invoke<DirectorState>("director_get_state");

/** 开始一轮对话。返回本次用户消息的 DB id（0 = 自由对话未落库）。 */
export const startDirectorChat = (message: string, channel: Channel<DirectorAgentEvent>) =>
  invoke<number>("director_start_chat", { message, channel });

export const stopDirectorChat = (id?: string) => invoke<void>("director_stop_chat", { id });

export const clearDirector = () => invoke<void>("director_clear");

export const getDirectorContext = (rebuild = false) =>
  invoke<DirectorContext>("director_get_context", { rebuild });

// ============================================================
// 摄影 Agent
// ============================================================

/** 可入镜的在场角色；avatar 为正常表情立绘的本地路径。 */
export interface PhotoSubject {
  role_id: number;
  name: string;
  folder: string;
  clothes: string;
  avatar: string | null;
}

export const getPhotoSubjects = () => invoke<PhotoSubject[]>("photography_get_subjects");

/** 按当前现场与入镜角色构图，返回 tags。 */
/** 画面 tags 与逐角色 tags；角色 tags 作为 NovelAI 的角色提示词单独发送。 */
export interface PhotoTags {
  scene: string;
  characters: { role_id: number; name: string; tags: string }[];
}

export const composePhoto = (extra: string, roleIds: number[], screenshot: string | null) =>
  invoke<PhotoTags>("photography_compose", { extra, roleIds, screenshot });

/** 构图前是否需要隐藏界面截图（开启截图且模型支持识图）。 */
export const photoScreenshotEnabled = () => invoke<boolean>("photography_screenshot_enabled");

/** 拍摄并暂存，返回预览 data URL。 */
export const shootPhoto = (tags: PhotoTags, roleIds: number[]) =>
  invoke<string>("photography_shoot", { tags, roleIds });

export const savePhotoToAlbum = (title: string) =>
  invoke<AlbumPhoto>("photography_save_to_album", { title });

export const discardPhoto = () => invoke<void>("photography_discard");
