import { ref } from "vue";
import { useGameStore } from "../../stores/modules/game";
import { useSettingsStore } from "../../stores/modules/settings";
import { useUIStore } from "../../stores/modules/ui/ui";
import type { ScriptEventType } from "../../types";
import { dialogueMerge } from "./dialogue-merge";
import { eventProcessorManager } from "./event-processor";

function splitNarration(text: string, limit: number): string[] {
  const paragraphs = text
    .replace(/\\r\\n|\\n|\\r/g, "\n")
    .replace(/\r\n?/g, "\n")
    .split("\n");
  const pages: string[] = [];
  for (const paragraph of paragraphs) {
    const characters = Array.from(paragraph.trim());
    while (characters.length > 0) {
      let end = Math.min(limit, characters.length);
      if (end < characters.length) {
        for (const punctuation of [/[。！？!?；;]/, /[，,、：:\s]/]) {
          let boundary = end - 1;
          while (boundary >= limit / 2 && !punctuation.test(characters[boundary])) boundary--;
          if (boundary >= limit / 2) {
            end = boundary + 1;
            break;
          }
        }
        while (end < characters.length && /[”’」』）】]/.test(characters[end])) end++;
      }
      const page = characters.splice(0, end).join("").trim();
      if (page) pages.push(page);
    }
  }
  return pages;
}

export class EventQueue {
  private queue: ScriptEventType[] = [];
  private isProcessing = false;
  private paused = true;
  private currentEvent: ScriptEventType | null = null;
  private currentResolve: (() => void) | null = null;
  private cancelTimer: (() => void) | null = null;
  private epoch = 0;
  private resetAfterDrain = false;
  private director: {
    id: string;
    parallel: boolean;
    waitingBoundary: boolean;
    environment: Promise<void>;
    cancelled: boolean;
    error: string | null;
    finish: ((error: string | null) => void) | null;
  } | null = null;
  private environments = new Map<string, NonNullable<EventQueue["director"]>>();
  /**
   * 队列状态的版本号：收下事件、处理完一轮时递增。
   *
   * currentStatus 会被思考结束、状态复位这些时机提前打回 input，未必跟着队列走；
   * 「这一轮真的播完了吗」的判定（主动对话投放条件）得同时看队列，就需要一个
   * 能 watch 的信号。
   */
  public readonly version = ref(0);

  addEvent(event: ScriptEventType) {
    if ((event.type === "error" || event.type === "status_reset") && this.currentResolve) {
      if (this.director) this.director.error = "播放被错误或状态复位打断";
      this.currentResolve();
      this.currentResolve = null;
      this.queue = [];
      dialogueMerge.armed = false;
    }

    // 台词合并判定：新 reply 到达时，若当前展示的 i 句仍在展示、同角色、够短、
    // 且队列无挡路事件（i+1 就是下一条要处理的）→ 武装，
    // 由 MainChat 在 i 展示完成时自动续打（merge 优先于 AUTO）、GameDialog 走追加路径。
    // 「i 仍在展示」的判据：
    //   - 非 AUTO：只看瞬时打字/音频状态（i 展示期间到达才合并）——保持原语义。
    //   - AUTO：放宽为「队列正停着等推进」（isWaitingForUser，currentResolve 挂起）。
    //     AUTO 的推进延迟可调、AI 连发时 i+1 常落在 i 已展示完、AUTO 还没推进的窗口，
    //     此时仍应合并。isWaitingForUser 在 i 展示期间到被推进前恒为 true，比瞬时状态稳。
    // 不含用户点击（点击跳过后 isTyping 已变 false，但武装已在到达时定格）。
    if (event.type === "reply") {
      const settings = useSettingsStore();
      const gameStore = useGameStore();
      const uiStore = useUIStore();
      const stillShowing = uiStore.autoMode
        ? this.getState().isWaitingForUser
        : dialogueMerge.isTyping || dialogueMerge.isAudioPlaying;
      if (
        settings.text.mergeLineThreshold > 0 &&
        stillShowing &&
        event.roleId === gameStore.currentInteractRoleId &&
        dialogueMerge.mergedLength + event.message.length <= settings.text.mergeLineThreshold &&
        !this.queue.some((e) => e.type !== "thinking")
      ) {
        // console.log("初始台词 第二句 融合允许");
        dialogueMerge.armed = true;
        dialogueMerge.armedRoleId = event.roleId;
      }
    }

    if (event.type === "narration") {
      const pages = splitNarration(event.text, useUIStore().isNarrowScreen ? 60 : 120);
      if (pages.length === 0) this.queue.push({ ...event, text: "", duration: 0 });
      this.queue.push(
        ...pages.map((text, index) => ({
          ...event,
          text,
          isFinal: index === pages.length - 1 ? event.isFinal : false,
        })),
      );
    } else {
      this.queue.push(event);
    }
    this.version.value++;
    if (!this.isProcessing && !this.paused) {
      this.processQueue();
    }
  }

  private async processQueue() {
    const epoch = this.epoch;
    this.isProcessing = true;
    try {
      while (this.queue.length > 0 && epoch === this.epoch) {
        const event = this.queue.shift();
        if (event) {
          // 如果当前事件是thinking类型，且队列后面还有别的事件，则跳过
          if (event.type === "thinking" && this.queue.length > 0) {
            continue;
          }
          this.currentEvent = event;
          try {
            await this.processSingleEvent(event, epoch);
          } catch (error) {
            console.error("处理事件失败:", error, event);
            if (this.director) this.director.error = String(error);
            this.resetToInputState();
          }
        }
      }
    } finally {
      if (epoch !== this.epoch) return;
      this.isProcessing = false;
      if (this.currentEvent?.isFinal || this.resetAfterDrain) {
        this.resetAfterDrain = false;
        this.resetToInputState();
      }
      // 队列处理告一段落：外部据此重判「这一轮是不是播完了」
      this.version.value++;
      this.director?.finish?.(this.director.error);
    }
  }

  private async processSingleEvent(event: ScriptEventType, epoch: number): Promise<void> {
    // 处理事件并等待完成
    await eventProcessorManager.processEvent(event);
    if (
      epoch !== this.epoch ||
      (this.director?.cancelled && !this.director.parallel && !this.director.waitingBoundary)
    )
      return;

    // 空文本的收尾 reply 没有任何可展示内容，"等待用户继续"会变成永久等待——
    // 打字机无字可打、自动续打钩子不会触发、用户面对一片空白也无处可点。
    // 这种事件直接回到输入态。（真实案例：模型回复以空段收尾导致整个对话框卡死）
    if (
      event.type === "reply" &&
      event.isFinal === true &&
      this.queue.length === 0 &&
      !String(event.message ?? "").trim()
    ) {
      this.resetToInputState();
      return;
    }

    // 如果事件需要等待用户继续，就等待
    if (this.shouldWaitForUser(event)) {
      await this.waitForUserContinue();
    } else {
      await this.waitForDuration(event.duration);
      console.log("等待" + event.duration + "秒");
    }
  }

  private shouldWaitForUser(event: ScriptEventType): boolean {
    // 明确检查 duration 是否为 null 或 undefined
    if (event.duration === null || event.duration === undefined) {
      return true; // 没有设置 duration，等待用户
    }

    // duration 为负数时等待用户
    if (event.duration < 0) {
      return true;
    }

    // duration 为 0 或正数时，不等待用户
    return false;
  }

  private waitForUserContinue(): Promise<void> {
    return new Promise((resolve) => {
      this.currentResolve = resolve;
      // 设置游戏状态为等待用户输入
      const gameStore = useGameStore();
      gameStore.currentStatus = "responding";
    });
  }

  // 用户继续的方法
  public continue(): boolean {
    let needWait = false; // 这个用于标记下个消息是否还没到来，要想继续还需要等待的信号

    if (this.currentResolve) {
      this.currentResolve();
      this.currentResolve = null;
    }

    // 假如当前消息不是最后一个，但是队列事件已经没了
    if (!this.currentEvent?.isFinal && this.queue.length === 0) {
      needWait = true;
      console.log("后面的消息还没到，请稍等，最后一个消息是:", this.currentEvent);
    }

    return needWait;
  }

  clear() {
    this.epoch++;
    this.currentResolve?.();
    this.cancelTimer?.();
    this.director?.finish?.("播放队列已清空，插播未完成");
    if (this.director) this.closeStory(this.director.id);
    this.director = null;
    this.environments.clear();
    this.resetAfterDrain = false;
    this.queue = [];
    this.isProcessing = false;
    this.paused = true;
    this.currentResolve = null;
    this.resetToInputState();
    this.version.value++;
  }

  /** 恢复事件队列消费（MainChat 就绪后调用） */
  resume() {
    this.paused = false;
    if (this.queue.length > 0 && !this.isProcessing) {
      this.processQueue();
    }
  }

  private resetToInputState() {
    this.currentEvent = null;
    dialogueMerge.armed = false;

    const gameStore = useGameStore();
    gameStore.currentStatus = this.director && !this.director.parallel ? "responding" : "input";
    gameStore.currentLine = "";
  }

  /** 查看队头「下一个要处理」的事件（跳过 thinking），不消费队列。 */
  peek(): ScriptEventType | null {
    return this.queue.find((e) => e.type !== "thinking") ?? null;
  }

  getState() {
    return {
      queueLength: this.queue.length,
      isProcessing: this.isProcessing,
      isWaitingForUser: this.currentResolve !== null,
    };
  }

  private waitForDuration(duration: number): Promise<void> {
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.cancelTimer = null;
        resolve();
      }, duration * 1000);
      this.cancelTimer = () => {
        clearTimeout(timer);
        this.cancelTimer = null;
        resolve();
      };
    });
  }

  beginDirector(id: string, parallel = false, handoff = false): string | null {
    const game = useGameStore();
    if (
      this.paused ||
      (!parallel && this.director) ||
      this.environments.has(id) ||
      (!parallel &&
        !handoff &&
        (this.isProcessing || this.queue.length || game.currentStatus !== "input"))
    ) {
      return "主聊天尚未播放完毕或未进入聊天页，请稍后再操作舞台";
    }
    const stage: NonNullable<EventQueue["director"]> = {
      id,
      parallel,
      waitingBoundary: handoff,
      environment: Promise.resolve(),
      cancelled: false,
      error: null,
      finish: null,
    };
    if (parallel) this.environments.set(id, stage);
    else this.director = stage;
    if (!parallel) game.currentStatus = "responding";
    this.version.value++;
    return null;
  }

  async beginStory(id: string): Promise<string | null> {
    if (useGameStore().runningScript) return "已有剧本正在运行";
    const error = this.beginDirector(id, false, true);
    if (error) return error;
    const director = this.director!;
    const result = await this.finishDirector(id, false);
    if (this.director !== director || director.cancelled) return "剧情交接已取消";
    if (result) return result;
    director.waitingBoundary = false;
    director.finish = null;
    const game = useGameStore();
    game.enterStoryMode("自动小剧情");
    game.runningScript!.directorPlaybackId = id;
    game.scriptReadCursor = null;
    return result;
  }

  private closeStory(id: string) {
    const game = useGameStore();
    if (game.runningScript?.directorPlaybackId !== id) return;
    game.exitStoryMode();
    game.scriptReadCursor = null;
    useUIStore().showPlayerHintLine = "";
  }

  applyDirectorEnvironment(id: string, event: ScriptEventType) {
    const director = this.findDirector(id);
    if (!director || director.id !== id || director.cancelled) return;
    director.environment = director.environment
      .then(async () => {
        if (this.findDirector(id) !== director || director.cancelled) return;
        if (
          !["background", "background_effect", "music", "sound", "ambient"].includes(event.type)
        ) {
          throw new Error("该事件不能作为独立环境更新执行");
        }
        if (!(await eventProcessorManager.processEvent({ ...event, immediate: true }))) {
          throw new Error("环境事件处理器尚未就绪");
        }
      })
      .catch((error) => {
        director.error = String(error);
      });
  }

  async finishDirector(id: string, cancelled: boolean): Promise<string | null> {
    const director = this.findDirector(id);
    if (director?.id !== id) return "插播已经失效";
    if (cancelled) this.cancelDirector(id);
    await director.environment;
    if (this.findDirector(id) !== director) return "插播已经失效";
    if (director.parallel || (!this.isProcessing && this.queue.length === 0)) return director.error;
    return new Promise((resolve) => {
      this.director!.finish = resolve;
    });
  }

  cancelDirector(id: string) {
    const director = this.findDirector(id);
    if (!director) return;
    director.cancelled = true;
    if (director.parallel) return;
    if (director.waitingBoundary) {
      director.finish?.("剧情交接已取消");
      return;
    }
    this.queue = [];
    this.currentResolve?.();
    this.currentResolve = null;
    this.cancelTimer?.();
  }

  releaseDirector(id: string) {
    if (this.environments.has(id)) {
      this.cancelDirector(id);
      this.environments.delete(id);
      return;
    }
    if (this.director?.id !== id) return;
    this.closeStory(id);
    const preserveReply = this.director.parallel || this.director.waitingBoundary;
    this.cancelDirector(id);
    this.director = null;
    if (preserveReply) return;
    if (!this.isProcessing) this.resetToInputState();
    else this.resetAfterDrain = true;
    this.version.value++;
  }

  private findDirector(id: string) {
    return this.director?.id === id ? this.director : this.environments.get(id);
  }
}

export const eventQueue = new EventQueue();
