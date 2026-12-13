import { computed, ref, watch } from "vue";
import { useGameStore } from "../../stores/modules/game";
import { useSettingsStore } from "../../stores/modules/settings";
import { useUIStore } from "../../stores/modules/ui/ui";
import type { ScriptEventType } from "../../types";
import { dialogueMerge } from "./dialogue-merge";
import { eventProcessorManager } from "./event-processor";

export class EventQueue {
  private queue: ScriptEventType[] = [];
  private isProcessing = false;
  private paused = true;
  private currentEvent: ScriptEventType | null = null;
  private currentResolve: (() => void) | null = null;
  private cancelTimer: (() => void) | null = null;
  private playback?: { failed: boolean };

  /** 清空时作废在途处理器和等待者，避免旧回调改写下一轮。 */
  readonly epoch = ref(0);
  /**
   * 队列状态的版本号：收下事件、处理完一轮时递增。
   *
   * currentStatus 会被思考结束、状态复位这些时机提前打回 input，未必跟着队列走；
   * 「这一轮真的播完了吗」的判定（主动对话投放条件）得同时看队列，就需要一个
   * 能 watch 的信号。
   */
  public readonly version = ref(0);

  private readonly idle = computed(() => {
    this.version.value;
    return (
      !this.isProcessing &&
      !this.queue.length &&
      !dialogueMerge.isTyping &&
      !dialogueMerge.isAudioPlaying
    );
  });

  /** 只有前一段已释放输入、语音及打字完成后，才可接收新的一段。 */
  readonly ready = computed(() => {
    this.version.value;
    return (
      !this.paused && !this.playback && this.idle.value && useGameStore().currentStatus === "input"
    );
  });

  /** 生产方可能分多次投递，片段之间队列暂时为空时仍保留当前输入状态。 */
  beginPlayback() {
    if (!this.ready.value) return;
    const playback = { failed: false };
    this.playback = playback;
    this.version.value++;
    return () => {
      if (this.playback !== playback) return;
      this.playback = undefined;
      this.resetToInputState();
      this.version.value++;
    };
  }

  failPlayback() {
    if (this.playback) this.playback.failed = true;
  }

  // 队列暂时为空也可能还会收到下一句，调用方应在本批事件全部投递后再等待。
  async waitForPlayback(): Promise<"complete" | "failed" | "aborted"> {
    const epoch = this.epoch.value;
    if (!this.idle.value) {
      await new Promise<void>((resolve) => {
        const stop = watch([this.idle, this.epoch], ([idle, current]) => {
          if (idle || current !== epoch) {
            stop();
            resolve();
          }
        });
      });
    }
    if (epoch !== this.epoch.value) return "aborted";
    return this.playback?.failed ? "failed" : "complete";
  }

  addEvent(event: ScriptEventType) {
    // 分段生成的思考结束信号只表示模型返回，输入由整段播放的生产方恢复。
    if (
      this.playback &&
      event.type === "thinking" &&
      (!event.isThinking || useGameStore().currentStatus === "responding")
    )
      return;
    if (event.type === "error" || event.type === "status_reset") {
      this.failPlayback();
      this.currentResolve?.();
      this.currentResolve = null;
      this.cancelTimer?.();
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
        dialogueMerge.armed = true;
        dialogueMerge.armedRoleId = event.roleId;
      }
    }

    this.queue.push(event);
    this.version.value++;
    if (!this.isProcessing && !this.paused) {
      this.processQueue();
    }
  }

  private async processQueue() {
    const epoch = this.epoch.value;
    this.isProcessing = true;
    try {
      while (!this.paused && this.queue.length > 0 && epoch === this.epoch.value) {
        const event = this.queue.shift();
        if (event) {
          // 如果当前事件是thinking类型，且队列后面还有别的事件，则跳过
          if (event.type === "thinking" && this.queue.length > 0) {
            continue;
          }
          this.currentEvent = event;
          try {
            await this.processSingleEvent(event);
          } catch (error) {
            if (epoch !== this.epoch.value) return;
            console.error("处理事件失败:", error, event);
            this.failPlayback();
            if (!this.playback) this.resetToInputState();
          }
        }
      }
    } finally {
      // 清空后可能已有下一批事件在播放，旧任务不能恢复输入。
      if (epoch === this.epoch.value) {
        this.isProcessing = false;
        if (!this.playback && this.currentEvent?.isFinal) {
          this.resetToInputState();
        }
        // 队列处理告一段落：外部据此重判「这一轮是不是播完了」
        this.version.value++;
      }
    }
  }

  private async processSingleEvent(event: ScriptEventType): Promise<void> {
    const epoch = this.epoch.value;
    if (!(await eventProcessorManager.processEvent(event))) {
      throw new Error("未注册事件处理器: " + event.type);
    }
    if (epoch !== this.epoch.value) return;

    // 空文本的收尾 reply 没有任何可展示内容，"等待用户继续"会变成永久等待——
    // 打字机无字可打、自动续打钩子不会触发、用户面对一片空白也无处可点。
    // 这种事件直接回到输入态。（真实案例：模型回复以空段收尾导致整个对话框卡死）
    if (event.type === "reply" && event.isFinal === true && !String(event.message ?? "").trim()) {
      if (!this.playback && !this.queue.length) this.resetToInputState();
      return;
    }

    // 如果事件需要等待用户继续，就等待
    if (this.shouldWaitForUser(event)) {
      await this.waitForUserContinue();
    } else if (event.duration > 0) {
      await this.waitForDuration(event.duration);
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
  public continue(byPlayer = false): boolean {
    if (byPlayer && this.playback && this.cancelTimer) {
      useUIStore().currentAvatarAudio = "None";
      this.cancelTimer();
    }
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

  clear(paused = true) {
    this.playback = undefined;
    this.currentResolve?.();
    this.cancelTimer?.();
    this.queue = [];
    this.isProcessing = false;
    this.paused = paused;
    this.currentResolve = null;
    useUIStore().currentAvatarAudio = "None";
    this.resetToInputState();
    this.epoch.value++;
    this.version.value++;
  }

  pause() {
    this.paused = true;
    this.version.value++;
  }

  /** 恢复事件队列消费（MainChat 就绪后调用） */
  resume() {
    this.paused = false;
    this.version.value++;
    if (this.queue.length > 0 && !this.isProcessing) {
      this.processQueue();
    }
  }

  private resetToInputState() {
    this.currentEvent = null;
    dialogueMerge.armed = false;

    const gameStore = useGameStore();
    gameStore.currentStatus = "input";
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
      paused: this.paused,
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
}

export const eventQueue = new EventQueue();
