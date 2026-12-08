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
import type { ToolRun } from "@/stores/modules/agent/state";
import * as api from "@/api/services/director";
import type {
  DirectorAgentEvent,
  DirectorContext,
  DirectorMessage,
  PhotoSubject,
} from "@/api/services/director";

export type DirectorTab = "chat" | "context" | "tools" | "photo";

/** 面板宽度限制：默认 420，最小 320，最大取 min(720, 55vw) 由视图侧钳制。 */
export const DIRECTOR_DEFAULT_WIDTH = 420;
export const DIRECTOR_MIN_WIDTH = 320;
export const DIRECTOR_MAX_WIDTH = 720;

/** 本轮正在流式产出的回复（Done 后转成 messages 里的一条）。 */
export interface DirectorStreaming {
  content: string;
  reasoning: string;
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
  activeCalls: ToolRun[];
  status: string;
  error: string;
  context: DirectorContext | null;
  loadingContext: boolean;
  toolHistory: ToolRun[];
  loadingTools: boolean;
  autoStory: api.AutoStoryState | null;

  /** 摄影：额外要求进 localStorage，其余为运行时状态 */
  photoExtra: string;
  photoTags: api.PhotoTags;
  photoSubjects: PhotoSubject[];
  photoSelected: number[];
  photoPreview: string;
  photoBusy: "" | "compose" | "shoot" | "save";
  photoError: string;
  photoSaved: boolean;
  photoTitle: string;
  /** 摄影截图进行中，主界面据此隐藏界面层。 */
  photoCapturing: boolean;
  /** 收藏后自增，相册据此刷新。 */
  albumVersion: number;
}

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
    autoStory: null,

    photoExtra: "",
    photoTags: { scene: "", characters: [] },
    photoSubjects: [],
    photoSelected: [],
    photoPreview: "",
    photoBusy: "",
    photoError: "",
    photoSaved: false,
    photoTitle: "",
    photoCapturing: false,
    albumVersion: 0,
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
      "autoStory",
      "photoTags",
      "photoSubjects",
      "photoSelected",
      "photoPreview",
      "photoBusy",
      "photoError",
      "photoSaved",
      "photoTitle",
      "photoCapturing",
      "albumVersion",
    ],
  },

  getters: {
    hasPhotoTags: (state): boolean =>
      !!state.photoTags.scene.trim() || state.photoTags.characters.some((c) => c.tags.trim()),

    /** 状态点：不可用 / 生成中 / 空闲。 */
    statusKind: (state): "unavailable" | "running" | "idle" => {
      if (!state.available) return "unavailable";
      return state.running ? "running" : "idle";
    },
  },

  actions: {
    /** 首次挂载拉状态；已就绪后不重复拉，避免抹掉进行中的流式内容。 */
    async init() {
      if (this.ready) return;
      await this.loadState();
    },

    async loadState() {
      // 刷新只读取当前操作代号。
      const gen = opSeq;
      try {
        const state = await api.getDirectorState();
        if (gen !== opSeq) return;
        if (this.saveId !== state.saveId) {
          opSeq++;
          this.context = null;
          this.toolHistory = [];
          this.activeCalls = [];
          this.streaming = null;
        }
        this.ready = true;
        this.available = state.available;
        this.saveBound = state.saveBound;
        this.saveId = state.saveId;
        this.running = state.running;
        // 流式中不回灌历史：本地已流出的正文比后端落库状态新
        if (!this.streaming) this.messages = state.messages;
        if (state.persistenceError) this.error = state.persistenceError;
      } catch (err) {
        if (gen !== opSeq) return;
        // 后端未接入时命令不存在，这里只记下原因，由视图给空态
        this.ready = false;
        this.available = false;
        this.error = String(err);
        return;
      }
      await this.loadSaveTitle(opSeq);
      await this.loadAutoStory();
    },

    async loadAutoStory() {
      const seq = ++autoSeq;
      const session = opSeq;
      try {
        const state = await api.getAutoStory();
        if (seq === autoSeq && session === opSeq) this.autoStory = state;
      } catch (error) {
        if (seq === autoSeq && session === opSeq) this.error = String(error);
      }
    },

    async configureAutoStory(enabled: boolean, interval: number) {
      try {
        await api.setAutoStory(enabled, interval);
      } catch (error) {
        this.error = String(error);
      }
      await this.loadAutoStory();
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
            status: "running",
            output: "",
          });
          break;
        case "tool_result": {
          const call = this.activeCalls.find((c) => c.callId === event.call_id);
          if (call) {
            call.status = event.ok ? "done" : "error";
            call.output = event.output || event.error || "";
          }
          break;
        }
        case "done":
          this.finish(event.final_text, event.message_id);
          void this.loadState();
          break;
        case "error":
          this.fail(event.message);
          void this.loadState();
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
        this.toolHistory = [
          ...new Map([...this.toolHistory, ...calls].map((call) => [call.callId, call])).values(),
        ];
        this.activeCalls = [];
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
      for (const call of this.activeCalls) {
        if (call.status === "running") {
          call.status = "error";
          call.output = message;
        }
      }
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
      const gen = opSeq;
      this.status = "正在停止并保存回复…";
      try {
        await api.stopDirectorChat();
        if (opSeq === gen || (opSeq === gen + 1 && !this.running)) await this.loadState();
      } catch (err) {
        this.error = String(err);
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
      this.error = "";
    },

    /** 「查看记忆」：默认展示上次实际请求的快照，rebuild 时按当前世界状态重算。 */
    async loadContext(rebuild = false) {
      const gen = opSeq;
      // 只读刷新不参与会话代号：与其它刷新并发时不该互相作废
      this.loadingContext = true;
      try {
        const context = await api.getDirectorContext(rebuild);
        if (gen !== opSeq) return;
        this.context = context;
      } catch (err) {
        if (gen !== opSeq) return;
        this.context = null;
        this.error = String(err);
      } finally {
        this.loadingContext = false;
      }
    },

    async loadToolHistory() {
      const gen = opSeq;
      this.loadingTools = true;
      try {
        const history = await api.getDirectorToolHistory();
        if (gen !== opSeq) return;
        this.toolHistory = historyCalls(history);
      } catch (err) {
        if (gen !== opSeq) return;
        this.toolHistory = [];
        this.error = String(err);
      } finally {
        this.loadingTools = false;
      }
    },

    /** 刷新在场角色；新出现的角色默认勾选，离场的移出勾选。 */
    async loadPhotoSubjects() {
      try {
        const subjects = await api.getPhotoSubjects();
        const known = new Set(this.photoSubjects.map((s) => s.role_id));
        const ids = new Set(subjects.map((s) => s.role_id));
        this.photoSelected = [
          ...this.photoSelected.filter((id) => ids.has(id)),
          ...subjects.filter((s) => !known.has(s.role_id)).map((s) => s.role_id),
        ];
        this.photoSubjects = subjects;
      } catch (err) {
        this.photoError = String(err);
      }
    },

    /** `screenshot` 为前端隐藏界面后拍下的主窗口截图路径。 */
    async composePhoto(screenshot: string | null = null) {
      if (this.photoBusy) return;
      this.photoBusy = "compose";
      this.photoError = "";
      try {
        this.photoTags = await api.composePhoto(this.photoExtra, this.photoSelected, screenshot);
      } catch (err) {
        this.photoError = String(err);
      } finally {
        this.photoBusy = "";
      }
    },

    async shootPhoto() {
      if (this.photoBusy || !this.hasPhotoTags) return;
      this.photoBusy = "shoot";
      this.photoError = "";
      this.photoSaved = false;
      try {
        this.photoPreview = await api.shootPhoto(this.photoTags, this.photoSelected);
        this.photoTitle = "";
      } catch (err) {
        this.photoError = String(err);
      } finally {
        this.photoBusy = "";
      }
    },

    async savePhoto() {
      if (this.photoBusy || !this.photoPreview) return;
      this.photoBusy = "save";
      this.photoError = "";
      try {
        await api.savePhotoToAlbum(this.photoTitle);
        this.photoSaved = true;
        this.albumVersion++;
      } catch (err) {
        this.photoError = String(err);
      } finally {
        this.photoBusy = "";
      }
    },

    async discardPhoto() {
      this.photoPreview = "";
      this.photoSaved = false;
      this.photoTitle = "";
      await api.discardPhoto().catch(() => {});
    },

    /** 切换角色或存档时清空摄影内容并重新取在场角色。 */
    async resetPhoto() {
      this.photoExtra = "";
      this.photoTags = { scene: "", characters: [] };
      this.photoSubjects = [];
      this.photoSelected = [];
      this.photoError = "";
      await this.discardPhoto();
      await this.loadPhotoSubjects();
    },
  },
});

/** 唯一一套防竞态代号：会话切换、停止、完成、出错都自增它。 */
let opSeq = 0;
let autoSeq = 0;

/** 后端历史在读取时转换为工具卡片数据。 */
function historyCalls(messages: DirectorMessage[]): ToolRun[] {
  const results = new Map(
    messages.filter((m) => m.role === "tool").map((m) => [m.toolCallId, m.content]),
  );
  return messages.flatMap((message) =>
    (message.toolCalls ?? []).map((call): ToolRun => {
      const output = results.get(call.id);
      let args = {};
      let status: ToolRun["status"] = output === undefined ? "error" : "done";
      try {
        args = JSON.parse(call.function.arguments);
      } catch {
        /* 原始参数供详情展示 */
      }
      try {
        if (output && JSON.parse(output).ok === false) status = "error";
      } catch {
        /* 非 JSON 结果按正文展示 */
      }
      return {
        callId: call.id,
        tool: call.function.name.replace(/^director_/, ""),
        args,
        rawArgs: call.function.arguments,
        status,
        output: output ?? "未收到工具执行结果",
      };
    }),
  );
}
