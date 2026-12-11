import { ref } from "vue";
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
  private epoch = 0;
  private resetAfterDrain = false;
  private restoreDirectorRole: number | null = null;
  readonly chatUnit = ref<{ id: string; generated: boolean; closing: boolean } | null>(null);
  readonly voiceBusy = ref(false);
  onUnitAbort?: (id: string) => void;
  onChoiceAbort?: (id: string) => void;
  readonly directorChoices = ref<{ id: string; options: string[]; inScene?: boolean } | null>(null);
  readonly directorStage = ref(false);
  readonly directorAnswer = ref<string | null>(null);
  private answerRelease: ((played: boolean) => void) | null = null;
  private director: {
    id: string;
    parallel: boolean;
    previousRole: number | null;
    options: string[] | null;
    environment: Promise<void>;
    cancelled: boolean;
    error: string | null;
    finish: ((error: string | null) => void) | null;
  } | null = null;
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

    this.queue.push(event);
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
      if (this.restoreDirectorRole !== null) {
        this.restoreChatTarget(this.restoreDirectorRole);
        this.restoreDirectorRole = null;
      }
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
      this.restoreDirectorRole !== null ||
      (this.director?.cancelled && !this.director.parallel)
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
      await this.waitForDuration(
        event.duration,
        event.type === "reply" && !!this.director && !this.director.parallel,
      );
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
  public continue(byPlayer = false): boolean {
    if (byPlayer && this.directorStage.value && this.cancelTimer) {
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

  clear() {
    const unit = this.chatUnit.value;
    this.chatUnit.value = null;
    useUIStore().currentAvatarAudio = "None";
    this.voiceBusy.value = false;
    if (unit) this.onUnitAbort?.(unit.id);
    this.discardDirectorChoice();
    this.directorStage.value = false;
    this.restoreDirectorRole = null;
    this.epoch++;
    this.currentResolve?.();
    this.cancelTimer?.();
    this.director?.finish?.("播放队列已清空，插播未完成");
    this.director = null;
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

  private waitForDuration(duration: number, watchReply = false): Promise<void> {
    return new Promise((resolve) => {
      const deadline = Date.now() + 90_000;
      const finish = () => {
        this.cancelTimer = null;
        resolve();
      };
      const check = () => {
        if (
          watchReply &&
          Date.now() < deadline &&
          (dialogueMerge.isTyping || dialogueMerge.isAudioPlaying || this.voiceBusy.value)
        ) {
          timer = setTimeout(check, 200);
        } else finish();
      };
      let timer = setTimeout(check, duration * 1000);
      this.cancelTimer = () => {
        clearTimeout(timer);
        finish();
      };
    });
  }

  finishUnitIfReady(): string | undefined {
    const unit = this.chatUnit.value;
    if (!unit?.generated || unit.closing || this.paused || this.isProcessing || this.queue.length ||
        this.voiceBusy.value || dialogueMerge.isTyping) return;
    unit.closing = true;
    return unit.id;
  }

  beginDirector(id: string, parallel = false): string | null {
    const game = useGameStore();
    if (this.paused) return "请进入主聊天页后再操作舞台";
    if (this.director) return parallel ? "已有导演插播正在播放" : "stage_busy";
    if (!parallel && (
      this.isProcessing || this.queue.length || this.voiceBusy.value || dialogueMerge.isTyping ||
      (this.chatUnit.value ? !this.chatUnit.value.closing : game.currentStatus !== "input")
    )) return "stage_busy";
    this.director = {
      id,
      parallel,
      previousRole: game.currentInteractRoleId,
      options: null,
      environment: Promise.resolve(),
      cancelled: false,
      error: null,
      finish: null,
    };
    if (!parallel) {
      this.discardDirectorChoice();
      this.directorStage.value = true;
      game.currentStatus = "responding";
    }
    this.version.value++;
    return null;
  }

  addDirectorEvent(
    id: string,
    event: ScriptEventType | { type: "director_choices"; options: string[] },
  ) {
    const director = this.director;
    if (!director || director.id !== id || director.parallel || director.cancelled) return;
    if (event.type === "director_choices") {
      director.options = event.options;
    } else {
      this.addEvent(event);
    }
  }

  applyDirectorEnvironment(id: string, event: ScriptEventType) {
    const director = this.director;
    if (!director || director.id !== id || director.cancelled) return;
    if (!director.parallel) {
      this.addDirectorEvent(id, event);
      return;
    }
    director.environment = director.environment
      .then(async () => {
        if (this.director !== director || director.cancelled) return;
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
    const director = this.director;
    if (director?.id !== id) return "插播已经失效";
    if (cancelled) this.cancelDirector(id);
    await director.environment;
    if (this.director !== director) return "插播已经失效";
    const error =
      !director.parallel && (this.isProcessing || this.queue.length)
        ? await new Promise<string | null>((resolve) => {
            director.finish = resolve;
          })
        : director.error;
    return error;
  }

  openDirectorChoice(id: string) {
    const director = this.director;
    if (director?.id !== id || director.cancelled || !director.options) return false;
    this.directorChoices.value = { id, options: director.options, inScene: true };
    director.options = null;
    useGameStore().currentStatus = "input";
    return true;
  }

  discardDirectorChoice() {
    const choice = this.directorChoices.value;
    if (choice?.inScene) this.onChoiceAbort?.(choice.id);
    this.directorChoices.value = null;
    this.directorAnswer.value = null;
    this.answerRelease?.(false);
    this.answerRelease = null;
  }

  consumeDirectorChoice(id: string) {
    if (this.directorChoices.value?.id !== id || this.directorAnswer.value) return;
    this.directorChoices.value = null;
    this.directorAnswer.value = id;
    return new Promise<boolean>((resolve) => { this.answerRelease = resolve; });
  }

  cancelDirector(id: string) {
    if (this.directorChoices.value?.id === id) this.directorChoices.value = null;
    if (this.director?.id !== id) return;
    this.director.cancelled = true;
    this.interruptDirectorWait();
  }

  private interruptDirectorWait() {
    if (this.director?.parallel) return;
    this.currentResolve?.();
    this.currentResolve = null;
    this.cancelTimer?.();
  }

  releaseDirector(id: string, cancelled: boolean) {
    const director = this.director;
    if (director?.id !== id) return;
    this.interruptDirectorWait();
    this.director = null;
    if (director.parallel) return;
    const played = !cancelled && !director.cancelled;
    if (this.directorChoices.value?.id === id) this.directorChoices.value = null;
    if (played && director.options) this.directorChoices.value = { id, options: director.options };
    this.directorStage.value = false;
    this.answerRelease?.(played);
    this.answerRelease = null;

    const target = director.previousRole ?? -1;
    if (this.isProcessing) {
      this.restoreDirectorRole = target;
      this.resetAfterDrain = true;
    } else {
      this.restoreChatTarget(target);
      this.resetToInputState();
    }
    this.version.value++;
  }

  private restoreChatTarget(roleId: number) {
    const game = useGameStore();
    game.currentInteractRoleId = game.presentRoleIds?.includes(roleId) ? roleId : game.mainRoleId;
  }
}

export const eventQueue = new EventQueue();
