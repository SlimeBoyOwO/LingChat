import { invoke, type Channel } from "@tauri-apps/api/core";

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

/** 草案里的一条事件。 */
export interface DirectorDraftEvent {
  eventType: string;
  arguments: Record<string, unknown>;
  problem?: string | null;
}

/** 一份待确认的小剧本。 */
export interface DirectorDraftScript {
  id: string;
  title: string;
  summary: string;
  events: DirectorDraftEvent[];
  createdAt: string;
}

export type DirectorDraftState = "idle" | "generating" | "pending" | "applying" | "failed";

/** 草案状态 + 内容。 */
export interface DirectorDraftSnapshot {
  state: DirectorDraftState;
  draft: DirectorDraftScript | null;
  error: string | null;
}

/** 开关与草案的组合视图。 */
export interface DirectorModeState {
  enabled: boolean;
  interval: number;
  draft: DirectorDraftSnapshot;
}

/** 侧栏打开 / 存档切换后拉取的整体状态。 */
export interface DirectorState {
  available: boolean;
  saveBound: boolean;
  saveId: number | null;
  running: boolean;
  messages: DirectorMessage[];
  /** 导演模式开关 */
  draftEnabled: boolean;
  mode: DirectorDraftSnapshot;
  interval: number;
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

export const stopDirectorChat = () => invoke<void>("director_stop_chat");

export const clearDirector = () => invoke<void>("director_clear");

export const getDirectorContext = (rebuild = false) =>
  invoke<DirectorContext>("director_get_context", { rebuild });

export const getDirectorToolHistory = () => invoke<DirectorMessage[]>("director_get_tool_history");

export const getDirectorMode = () => invoke<DirectorModeState>("director_get_mode");

export const setDirectorMode = (enabled: boolean, interval?: number) =>
  invoke<DirectorDraftSnapshot>("director_set_mode", { enabled, interval });

export const getDirectorDraft = () => invoke<DirectorDraftSnapshot>("director_get_draft");

/** 确认投放。返回实际投递成功的事件条数。 */
export const confirmDirectorDraft = () => invoke<number>("director_confirm_draft");

export const discardDirectorDraft = () => invoke<DirectorDraftSnapshot>("director_discard_draft");
