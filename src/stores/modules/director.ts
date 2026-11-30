/**
 * 导演 Agent store（主聊天页右侧侧栏）。
 *
 * 只有界面偏好（开合 / 宽度 / 当前 tab）进 localStorage；消息、上下文快照、
 * 工具历史、草案都是后端运行时状态，持久化插件每次 mutation 全量写入，必须排除。
 *
 * 防竞态统一用一套机制：每次异步操作前记下当前代号，回来时比对，变了就丢弃结果。
 */
import { Channel } from "@tauri-apps/api/core";
import { defineStore } from "pinia";
import * as api from "@/api/services/director";
import type {
  DirectorAgentEvent,
  DirectorContext,
  DirectorDraftSnapshot,
  DirectorMessage,
  DirectorModeState,
} from "@/api/services/director";

export type DirectorTab = "chat" | "context" | "tools" | "draft";

/** 面板宽度限制：默认 420，最小 320，最大取 min(720, 55vw) 由视图侧钳制。 */
export const DIRECTOR_DEFAULT_WIDTH = 420;
export const DIRECTOR_MIN_WIDTH = 320;
export const DIRECTOR_MAX_WIDTH = 720;

/** 本轮正在流式产出的回复（Done 后转成 messages 里的一条）。 */
export interface DirectorStreaming {
  content: string;
  reasoning: string;
}

/** 一笔本轮工具调用，供「工具页」的「本轮进行中」段展示。 */
export interface DirectorActiveCall {
  callId: string;
  tool: string;
  args: unknown;
  ok: boolean | null;
  output: string;
  error: string | null;
}

export interface DirectorStoreState {
  /** 界面偏好 */
  open: boolean;
  width: number;
  activeTab: DirectorTab;

  /** 运行时状态（不持久化） */
  ready: boolean;
  available: boolean;
  saveBound: boolean;
  saveId: number | null;
  saveTitle: string | null;
  running: boolean;
  messages: DirectorMessage[];
  streaming: DirectorStreaming | null;
  activeCalls: DirectorActiveCall[];
  status: string;
  error: string;
  context: DirectorContext | null;
  loadingContext: boolean;
  toolHistory: DirectorMessage[];
  loadingTools: boolean;

  /** 小剧本 */
  draftEnabled: boolean;
  draftInterval: number;
  draft: DirectorDraftSnapshot;
  loadingDraft: boolean;
}

const emptyDraft = (): DirectorDraftSnapshot => ({ state: "idle", draft: null, error: null });

const emptyMessage = (
  role: DirectorMessage["role"],
  content: string,
  extra: Partial<DirectorMessage> = {},
): DirectorMessage => ({
  id: 0,
  role,
  content,
  reasoning: null,
  toolCalls: null,
  toolCallId: null,
  createdAt: "",
  ...extra,
});

export const useDirectorStore = defineStore("director", {
  state: (): DirectorStoreState => ({
    open: false,
    width: DIRECTOR_DEFAULT_WIDTH,
    activeTab: "chat",

    ready: false,
    available: true,
    saveBound: false,
    saveId: null,
    saveTitle: null,
    running: false,
    messages: [],
    streaming: null,
    activeCalls: [],
    status: "",
    error: "",
    context: null,
    loadingContext: false,
    toolHistory: [],
    loadingTools: false,

    draftEnabled: false,
    draftInterval: 5,
    draft: emptyDraft(),
    loadingDraft: false,
  }),

  persist: {
    key: "lingchat-director",
    exclude: [
      "ready",
      "available",
      "saveBound",
      "saveId",
      "saveTitle",
      "running",
      "messages",
      "streaming",
      "activeCalls",
      "status",
      "error",
      "context",
      "loadingContext",
      "toolHistory",
      "loadingTools",
      // 开关与间隔由后端持久化（director_set_mode 会落盘），前端只中继，
      // 自己再存一份会与后端不一致，故一并排除
      "draftEnabled",
      "draftInterval",
      "draft",
      "loadingDraft",
    ],
  },

  getters: {
    /** 状态点：不可用 / 生成中 / 空闲。 */
    statusKind: (state): "unavailable" | "running" | "idle" => {
      if (!state.available) return "unavailable";
      return state.running ? "running" : "idle";
    },
    /** 草案是否可确认投放。 */
    canConfirm: (state): boolean =>
      state.draft.state === "pending" && !!state.draft.draft && !state.running,
  },

  actions: {
    /** 首次挂载拉状态；已就绪后不重复拉，避免抹掉进行中的流式内容。 */
    async init() {
      if (this.ready) return;
      await this.loadState();
    },

    async loadState() {
      // 拉状态是只读刷新：不抢会话代号，否则被 confirmDraft 等调用时会把对方作废
      const gen = opSeq;
      try {
        const state = await api.getDirectorState();
        if (gen !== opSeq) return;
        this.ready = true;
        this.available = state.available;
        this.saveBound = state.saveBound;
        this.saveId = state.saveId;
        this.running = state.running;
        this.draft = state.mode;
        this.draftEnabled = state.draftEnabled;
        this.draftInterval = state.interval;
        // 流式中不回灌历史：本地已流出的正文比后端落库状态新
        if (!this.streaming) this.messages = state.messages;
        this.error = "";
      } catch (err) {
        if (gen !== opSeq) return;
        // 后端未接入时命令不存在，这里只记下原因，由视图给空态
        this.ready = false;
        this.available = false;
        this.error = String(err);
        return;
      }
      await this.loadSaveTitle(gen);
    },

    /** 存档标题只用于标题栏展示，查不到时由视图退回存档编号 */
    async loadSaveTitle(gen: number) {
      const saveId = this.saveId;
      this.saveTitle = null;
      if (saveId == null) return;
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        const res = await invoke<{ saves: { id: number; title: string }[] }>("list_saves", {
          page: 1,
          pageSize: 50,
        });
        if (gen !== opSeq || this.saveId !== saveId) return;
        this.saveTitle = res.saves.find((s) => s.id === saveId)?.title ?? null;
      } catch (err) {
        console.warn("[Director] 读取存档名失败:", err);
      }
    },

    async send(text: string) {
      const content = text.trim();
      if (!content || this.running) return;

      this.error = "";
      this.status = "";
      this.running = true;
      this.activeCalls = [];
      this.messages.push(emptyMessage("user", content));
      this.streaming = { content: "", reasoning: "" };

      const gen = ++opSeq;
      const channel = new Channel<DirectorAgentEvent>();
      channel.onmessage = (event) => {
        if (gen !== opSeq) return;
        this.handleEvent(event);
      };

      try {
        const id = await api.startDirectorChat(content, channel);
        if (gen !== opSeq) return;
        // 后端返回本条用户消息的 DB id（0 = 自由对话未落库）
        const last = this.messages[this.messages.length - 1];
        if (id > 0 && last && last.role === "user" && last.id === 0) last.id = id;
      } catch (err) {
        if (gen !== opSeq) return;
        this.fail(String(err));
      }
    },

    handleEvent(event: DirectorAgentEvent) {
      const s = this.streaming;
      switch (event.type) {
        case "status":
          this.status = event.content;
          break;
        case "message_delta":
          if (s) s.content += event.content;
          break;
        case "reasoning":
          if (s) s.reasoning += event.content;
          break;
        case "tool_call":
          this.activeCalls.push({
            callId: event.call_id,
            tool: event.tool,
            args: event.args,
            ok: null,
            output: "",
            error: null,
          });
          break;
        case "tool_result": {
          const call = this.activeCalls.find((c) => c.callId === event.call_id);
          if (call) {
            call.ok = event.ok;
            call.output = event.output;
            call.error = event.error;
          }
          break;
        }
        case "done":
          this.finish(event.final_text, event.message_id);
          break;
        case "error":
          this.fail(event.message);
          break;
      }
    },

    /** 正常收尾：把流式产出转成一条 assistant 消息。 */
    finish(finalText: string, messageId: number) {
      const s = this.streaming;
      const calls = this.activeCalls;
      this.streaming = null;
      this.running = false;
      this.status = "";
      // 本轮工具调用并入历史，供工具页「历史」段展示
      if (calls.length > 0) {
        this.toolHistory = [...this.toolHistory, ...calls.flatMap(callToMessages)];
      }
      opSeq++;
      if (!s) return;
      const content = s.content || finalText;
      const reasoning = s.reasoning || null;
      if (!content && !reasoning) return;
      this.messages.push(
        emptyMessage("assistant", content, {
          id: messageId > 0 ? messageId : 0,
          reasoning,
        }),
      );
    },

    /** 出错收尾：保留已经流给玩家看的内容，错误行显示在消息列表末尾。 */
    fail(message: string) {
      const s = this.streaming;
      this.error = message;
      this.streaming = null;
      this.running = false;
      this.status = "";
      opSeq++;
      if (s && (s.content || s.reasoning)) {
        this.messages.push(
          emptyMessage("assistant", s.content, { reasoning: s.reasoning || null }),
        );
      }
    },

    async stop() {
      if (!this.running) return;
      // 先本地收尾（界面立刻可继续输入），再让后端把半截回复落库后回灌
      this.finish("", 0);
      try {
        await api.stopDirectorChat();
        await this.loadState();
      } catch (err) {
        console.warn("[Director] 停止请求失败:", err);
      }
    },

    async clear() {
      if (this.running) return;
      const gen = ++opSeq;
      try {
        await api.clearDirector();
        if (gen !== opSeq) return;
      } catch (err) {
        this.error = String(err);
        return;
      }
      this.messages = [];
      this.context = null;
      this.toolHistory = [];
      this.activeCalls = [];
      this.draft = emptyDraft();
      this.error = "";
    },

    /** 「查看记忆」：默认展示上次实际请求的快照，rebuild 时按当前世界状态重算。 */
    async loadContext(rebuild = false) {
      // 只读刷新不参与会话代号：与其它刷新并发时不该互相作废
      const gen = opSeq;
      this.loadingContext = true;
      try {
        const context = await api.getDirectorContext(rebuild);
        if (gen !== opSeq) return;
        this.context = context;
        this.error = "";
      } catch (err) {
        if (gen !== opSeq) return;
        this.context = null;
        this.error = String(err);
      } finally {
        if (gen === opSeq) this.loadingContext = false;
      }
    },

    async loadToolHistory() {
      const gen = opSeq;
      this.loadingTools = true;
      try {
        const history = await api.getDirectorToolHistory();
        if (gen !== opSeq) return;
        this.toolHistory = history;
      } catch (err) {
        if (gen !== opSeq) return;
        this.toolHistory = [];
        this.error = String(err);
      } finally {
        if (gen === opSeq) this.loadingTools = false;
      }
    },

    // ==================== 小剧本 ====================

    async loadDraft() {
      const gen = opSeq;
      this.loadingDraft = true;
      try {
        const [mode, snapshot] = await Promise.all([
          api.getDirectorMode() as Promise<DirectorModeState>,
          api.getDirectorDraft(),
        ]);
        if (gen !== opSeq) return;
        this.draftEnabled = mode.enabled;
        this.draftInterval = mode.interval;
        this.draft = snapshot;
      } catch (err) {
        if (gen !== opSeq) return;
        this.error = String(err);
      } finally {
        if (gen === opSeq) this.loadingDraft = false;
      }
    },

    async setDraftEnabled(enabled: boolean) {
      this.draftEnabled = enabled;
      await this.applyMode();
    },

    async setDraftInterval(interval: number) {
      this.draftInterval = Math.min(20, Math.max(1, interval));
      await this.applyMode();
    },

    async applyMode() {
      const gen = ++opSeq;
      try {
        const snapshot = await api.setDirectorMode(this.draftEnabled, this.draftInterval);
        if (gen !== opSeq) return;
        this.draft = snapshot;
      } catch (err) {
        if (gen !== opSeq) return;
        this.error = String(err);
      }
    },

    /** 确认投放：事件按顺序播放，界面立刻回到可输入状态。 */
    async confirmDraft() {
      const gen = ++opSeq;
      this.loadingDraft = true;
      try {
        await api.confirmDirectorDraft();
        if (gen !== opSeq) return;
        this.draft = emptyDraft();
        // 投放的旁白会进台词表，回来后重新拉一次导演线与工具历史
        await Promise.all([this.loadToolHistory(), this.loadState()]);
      } catch (err) {
        if (gen !== opSeq) return;
        this.error = String(err);
      } finally {
        if (gen === opSeq) this.loadingDraft = false;
      }
    },

    async discardDraft() {
      const gen = ++opSeq;
      this.loadingDraft = true;
      try {
        const snapshot = await api.discardDirectorDraft();
        if (gen !== opSeq) return;
        this.draft = snapshot;
      } catch (err) {
        if (gen !== opSeq) return;
        this.error = String(err);
      } finally {
        if (gen === opSeq) this.loadingDraft = false;
      }
    },
  },
});

/** 唯一一套防竞态代号：会话切换、停止、完成、出错都自增它。 */
let opSeq = 0;

/** 一笔本轮调用落成 assistant(tool_calls) + tool 结果两条，工具页按这个配对展示。 */
function callToMessages(call: DirectorActiveCall): DirectorMessage[] {
  const toolCallId = call.callId || `local-${call.tool}`;
  return [
    emptyMessage("assistant", "", {
      toolCalls: [
        {
          id: toolCallId,
          type: "function",
          function: { name: `director_${call.tool}`, arguments: JSON.stringify(call.args ?? {}) },
        },
      ],
    }),
    emptyMessage("tool", call.output, { toolCallId }),
  ];
}

