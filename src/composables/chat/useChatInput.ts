/** 输入框的文本、发送与 ASR 接线 —— 主界面 GameDialog 与桌宠 ChatInput 共用 */
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
  toValue,
  watch,
  type ComputedRef,
  type MaybeRefOrGetter,
  type Ref,
} from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useI18n } from "vue-i18n";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useLlmProvidersStore } from "@/stores/modules/llm-providers";
import { convertInitLines } from "@/stores/modules/game/actions";
import { eventQueue } from "@/core/events/event-queue";
import { useScreenshot } from "@/composables/useScreenshot";
import { setInputHasText } from "@/composables/useCanDeliver";
import type { GameLineInit } from "@/api/services/game-info";
import {
  ASR_DISPLAY_MS,
  lockAsrForDisplay,
  registerAsrInputBridge,
  useAsrAutoSend,
  useAsrInput,
} from "@/composables/asr";
import { webmToWavPcm16Mono16k } from "@/utils/asrAudio";

export type AttachmentKind = "image" | "audio" | "text";

export interface ChatAttachment {
  path: string;
  name: string;
  kind: AttachmentKind;
}

const MAX_ATTACHMENTS = 3;
const EXT_KINDS: Record<string, AttachmentKind> = Object.fromEntries([
  ...["png", "jpg", "jpeg", "webp", "gif", "bmp"].map((e) => [e, "image"]),
  ...["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "amr"].map((e) => [e, "audio"]),
  ...["txt", "md", "json", "csv", "log", "yaml", "yml", "toml", "xml", "ini"].map((e) => [
    e,
    "text",
  ]),
]);
const VIDEO_EXTS = ["mp4", "mov", "webm", "mkv", "avi"];
/** 文件选择框的扩展名过滤，与 EXT_KINDS 一致 */
export const ATTACHMENT_EXTENSIONS = Object.keys(EXT_KINDS);

/** 主界面输入框的附件（本地路径），模块级单例：上传弹窗与发送逻辑共用 */
const attachments = ref<ChatAttachment[]>([]);

/** 附件的增删；加入时校验数量、图片张数、类型与音频模型配置，不合规的给出提示并跳过 */
export function useChatAttachments() {
  const { t } = useI18n();
  const uiStore = useUIStore();
  const llmStore = useLlmProvidersStore();
  const { hasScreenshot } = useScreenshot();

  const warn = (message: string) =>
    uiStore.showNotification({
      type: "warning",
      title: t("game.dialog.attach"),
      message,
      skipTipsCheck: true,
    });

  function add(paths: string[]) {
    for (const path of paths) {
      if (attachments.value.some((a) => a.path === path)) continue;
      const name = path.split(/[\\/]/).pop() ?? path;
      const ext = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
      const kind = EXT_KINDS[ext];
      if (VIDEO_EXTS.includes(ext)) {
        warn(t("game.dialog.videoNotSupported"));
        continue;
      }
      if (!kind) {
        warn(t("game.dialog.attachUnsupported", { name }));
        continue;
      }
      const images =
        attachments.value.filter((a) => a.kind === "image").length + (hasScreenshot.value ? 1 : 0);
      if (attachments.value.length >= MAX_ATTACHMENTS || (kind === "image" && images >= 1)) {
        warn(t("game.dialog.attachLimit"));
        continue;
      }
      if (kind === "audio" && !llmStore.canHandleAudio) {
        warn(t("game.dialog.audioModelMissing"));
        continue;
      }
      attachments.value.push({ path, name, kind });
    }
  }

  function remove(path: string) {
    attachments.value = attachments.value.filter((a) => a.path !== path);
  }

  function clear() {
    attachments.value = [];
  }

  return { attachments, add, remove, clear };
}

/** 高级语音输入的录音上限：16kHz 单声道 WAV 约 32KB/s，15 分钟落在 30MB 附件上限内 */
const MAX_RECORD_SECONDS = 15 * 60;
const voiceRecording = ref(false);
const voiceElapsed = ref(0);
let voiceRecorder: MediaRecorder | null = null;
let voiceTimer = 0;
let resumeAutoListen = false;

/** 高级语音输入：录一段原声（唱歌等），转成 WAV 后作为音频附件放进附件栏，与 ASR 互不相干 */
export function useVoiceRecording() {
  const { t } = useI18n();
  const uiStore = useUIStore();
  const llmStore = useLlmProvidersStore();
  const asrInput = useAsrInput();
  const { add } = useChatAttachments();

  const warn = (message: string) =>
    uiStore.showNotification({
      type: "warning",
      title: t("game.dialog.voiceRecord"),
      message,
      skipTipsCheck: true,
    });

  function restoreAutoListen() {
    if (!resumeAutoListen) return;
    resumeAutoListen = false;
    if (!asrInput.autoListenActive.value) asrInput.toggleAutoListenFunction();
  }

  async function finish(blob: Blob) {
    restoreAutoListen();
    try {
      const wav = await webmToWavPcm16Mono16k(blob);
      const path = await invoke<string>("save_voice_recording", wav);
      add([path]);
    } catch (e) {
      warn(t("game.dialog.voiceRecordFailed", { error: String(e) }));
    }
  }

  async function start() {
    if (voiceRecording.value || asrInput.phase.value !== "idle") return;
    if (!llmStore.canHandleAudio) {
      warn(t("game.dialog.audioModelMissing"));
      return;
    }
    // 唱歌等原声不能过降噪与自动增益，否则音乐会被当成噪声压掉
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
      });
    } catch (e) {
      warn(t("game.dialog.voiceRecordFailed", { error: String(e) }));
      return;
    }
    // 自动监听会把歌声当成说话送去识别，录音期间先暂停
    if (asrInput.autoListenActive.value) {
      asrInput.toggleAutoListenFunction();
      resumeAutoListen = true;
    }
    const chunks: Blob[] = [];
    const recorder = new MediaRecorder(stream);
    recorder.ondataavailable = (e) => chunks.push(e.data);
    recorder.onstop = () => {
      stream.getTracks().forEach((track) => track.stop());
      void finish(new Blob(chunks, { type: recorder.mimeType }));
    };
    recorder.start();
    voiceRecorder = recorder;
    voiceRecording.value = true;
    voiceElapsed.value = 0;
    voiceTimer = window.setInterval(() => {
      voiceElapsed.value++;
      if (voiceElapsed.value >= MAX_RECORD_SECONDS) stop();
    }, 1000);
  }

  function stop() {
    window.clearInterval(voiceTimer);
    voiceRecording.value = false;
    const recorder = voiceRecorder;
    voiceRecorder = null;
    if (recorder && recorder.state !== "inactive") recorder.stop();
  }

  return { recording: voiceRecording, elapsed: voiceElapsed, start, stop };
}

export interface UseChatInputOptions {
  trackDirectorUnit?: boolean;
  /** 未选择对话模型时的提示标题词条 key（两模式文案不同） */
  noModelTitleKey?: string;
  /** 未选择对话模型时的提示正文词条 key */
  noModelMessageKey?: string;
  /** 输入框常驻模式（主界面 inputDock）：开启后生成期间不清空草稿，保留预输入内容 */
  keepDraft?: MaybeRefOrGetter<boolean>;
}

export interface UseChatInputApi {
  /** 输入框文本。组件可重命名解构以复用原有模板绑定 */
  text: Ref<string>;
  /** IME 组合态（桌宠输入框用于判断是否算"有内容"） */
  isComposing: Ref<boolean>;
  /** 发送按钮禁用依据（等同于「AI 正在生成」） */
  isSending: ComputedRef<boolean>;
  /** 是否有草稿（桌宠用它决定失焦后是否保留输入框） */
  hasDraft: () => boolean;
  /**
   * 常驻模式输入框文字不透明度：异常终止 / 停止时驱动「淡出预输入 → 淡入旧输入 →
   * 下轮收缩完毕淡入恢复草稿」的过渡；非常驻恒为 1。
   */
  capsuleOpacity: Ref<number>;
  /** 常驻模式暂存的预输入草稿：异常终止时保存，下一轮胶囊收缩到位后恢复；手动停止则不保存 */
  stashDraft: Ref<string | null>;
  send: () => void;
  /** 停止本轮生成：整轮回滚台词表，并把本轮输入回填输入框 */
  stop: () => Promise<void>;
  sendChoice: (id: string, option: string) => void;
}

export function useChatInput(o?: UseChatInputOptions): UseChatInputApi {
  const { t } = useI18n();
  const gameStore = useGameStore();
  const uiStore = useUIStore();
  const llmStore = useLlmProvidersStore();
  const { hasScreenshot, screenshotBase64, clear: clearScreenshot } = useScreenshot();

  const text = ref("");
  const isComposing = ref(false);

  /** 本轮发出的内容，停止或生成失败后原样回填，便于改一个字重发 */
  const lastSent = ref<{
    text: string;
    screenshot: string | null;
    attachments: ChatAttachment[];
  } | null>(null);
  /** 回填期间屏蔽「回到 input 态就清空输入框」的 watch */
  const suppressClear = ref(false);
  /** 是否正有一个用户发起的回合在跑（把用户回合与主动消息区分开，停止只对前者显示） */
  const hasActiveTurn = ref(false);
  /** 停止请求进行中：防止连点重复触发 chat_stop */
  const isStopping = ref(false);

  const isSending = computed(() => gameStore.currentStatus === "thinking" && hasActiveTurn.value);
  const hasDraft = () => text.value.trim() !== "" || isComposing.value;

  // --- 常驻模式（dock）草稿淡入淡出 ---
  // 与 .dock-input 的 height/bottom 过渡（0.3s）对齐：展开/收缩动画时长、文字淡出时长
  const DOCK_SETTLE_MS = 300;
  const DOCK_FADE_MS = 200;
  /** 输入框文字不透明度，仅常驻模式下会被改动 */
  const capsuleOpacity = ref(1);
  /** 异常终止时暂存的预输入，等下一轮胶囊收缩到位再恢复 */
  const stashDraft = ref<string | null>(null);
  /** 递增序列号：新一轮终止/重发生成会作废上一轮还没跑完的淡入淡出计时器 */
  let restoreSeq = 0;

  const sleep = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));

  /** 用后端回滚后的台词表替换本地历史，并复位展示状态 */
  function applyRolledBackLines(lines: GameLineInit[]) {
    gameStore.setGameMessages(convertInitLines(lines));
    // clear() 会把队列置为暂停并复位到 input，主界面常驻，必须恢复消费
    eventQueue.clear();
    eventQueue.resume();
    uiStore.showCharacterLine = "";
    uiStore.currentAvatarAudio = "None";
    gameStore.thinkingLength = 0;
  }

  /**
   * 把本轮发送的文字与截图写回输入框。
   *
   * - 非常驻：立即回填（旧行为）。
   * - 常驻：先淡出框里残留的预输入并暂存（异常终止 / 手动停止都恢复它），胶囊展开
   *   动画结束后淡入本轮原文；用户重发、下一轮胶囊收缩到位后再淡入恢复这份预输入。
   *   发送请求秒失败时框已被 send() 清空，无预输入可暂存，仅淡入回填原文。
   */
  function restoreLastSent() {
    const sent = lastSent.value;
    if (!sent) return;
    if (!toValue(o?.keepDraft)) {
      text.value = sent.text;
      screenshotBase64.value = sent.screenshot;
      hasScreenshot.value = Boolean(sent.screenshot);
      attachments.value = sent.attachments;
      return;
    }
    // 回填前框里剩下的就是用户的预输入，暂存供下一轮恢复；为空则不暂存
    stashDraft.value = text.value.trim() !== "" ? text.value : null;
    const seq = ++restoreSeq;
    capsuleOpacity.value = 0;
    // 淡出预输入到位后换成旧输入（此刻文字透明，换值不可见）
    window.setTimeout(() => {
      if (seq !== restoreSeq) return;
      text.value = sent.text;
      screenshotBase64.value = sent.screenshot;
      hasScreenshot.value = Boolean(sent.screenshot);
      attachments.value = sent.attachments;
    }, DOCK_FADE_MS);
    // 胶囊展开动画结束，淡入本轮原文
    window.setTimeout(() => {
      if (seq !== restoreSeq) return;
      capsuleOpacity.value = 1;
    }, DOCK_SETTLE_MS);
  }

  // 输入框内容变化 → 通知 can_deliver 追踪（主动搭话的门控之一）
  watch(text, (val) => setInputHasText(Boolean(val.trim())), { immediate: true });

  // AI 回复到达 / 回到 input 态即清空输入框
  watch(
    [() => uiStore.showCharacterLine, () => gameStore.currentStatus],
    ([newLine, newStatus], [oldLine, oldStatus]) => {
      // 回合结束即释放「用户回合」标记（成功/失败/停止都走这里）
      if (newStatus === "input") hasActiveTurn.value = false;
      if (suppressClear.value) return;
      // 常驻模式下整段跳过清空，预输入内容跨回合保留
      if (toValue(o?.keepDraft)) return;
      // 只在状态真正切回 input、或 responding 阶段来了新台词时清空；
      // 回填后同类状态再赋值不应清掉用户草稿
      const backToInput = newStatus === "input" && oldStatus !== "input";
      const lineArrived = newStatus === "responding" && Boolean(newLine) && newLine !== oldLine;
      if (backToInput || lineArrived) text.value = "";
    },
  );

  // 常驻模式：异常终止把预输入暂存后，用户重发进入新一轮生成（胶囊收缩），
  // 等收缩动画到位再把暂存的草稿淡入恢复。手动停止时 stashDraft 为 null，不会触发。
  watch(
    () => gameStore.currentStatus,
    async (status, prev) => {
      if (!toValue(o?.keepDraft) || !stashDraft.value) return;
      if (prev !== "input" || status === "input") return;
      const draft = stashDraft.value;
      const seq = ++restoreSeq;
      await sleep(DOCK_SETTLE_MS); // 等胶囊收缩到位
      if (seq !== restoreSeq) return;
      capsuleOpacity.value = 0; // 淡出（此刻输入框为空）
      await sleep(DOCK_FADE_MS);
      if (seq !== restoreSeq) return;
      stashDraft.value = null;
      text.value = draft;
      capsuleOpacity.value = 1; // 淡入恢复的草稿
    },
  );

  function sendChoice(id: string, option: string) {
    const choices = eventQueue.directorChoices.value;
    if (choices?.id !== id || !choices.options.includes(option) || gameStore.runningScript) return;
    send(option);
  }

  function send(override?: string, afterScene = false, screenshot = screenshotBase64.value, queuedFiles?: typeof attachments.value) {
    const choices = eventQueue.directorChoices.value;
    if (!gameStore.runningScript && (gameStore.currentStatus !== "input" ||
        eventQueue.directorAnswer.value ||
        (!choices?.inScene && (eventQueue.chatUnit.value || eventQueue.directorStage.value)))) return;
    const trimmed = (override ?? text.value).trim();
    const files = queuedFiles ?? (gameStore.runningScript || override !== undefined ? [] : attachments.value);
    if (!trimmed && files.length === 0) return;

    // 检查对话模型是否已选择
    if (!llmStore.roles.chat) {
      uiStore.showNotification({
        type: "warning",
        title: t(o?.noModelTitleKey ?? "game.dialog.noModelTitle"),
        message: t(o?.noModelMessageKey ?? "game.dialog.noModelMessage"),
        skipTipsCheck: true,
      });
      return;
    }

    if (choices?.inScene && trimmed && !trimmed.startsWith("/")) {
      const { id } = choices;
      const played = eventQueue.consumeDirectorChoice(id);
      if (!played) return;
      void invoke("director_stage_ack", { id, phase: "choice" })
        .then(() => played)
        .then(async (ok) => {
          if (!ok || eventQueue.directorAnswer.value !== id) return;
          if (eventQueue.chatUnit.value) {
            await new Promise<void>((resolve) => {
              const stop = watch([eventQueue.chatUnit, eventQueue.directorAnswer], ([unit, answer]) => {
                if (!unit || answer !== id) { stop(); resolve(); }
              });
            });
          }
          if (eventQueue.directorAnswer.value !== id) return;
          eventQueue.directorAnswer.value = null;
          send(trimmed, true, screenshot, files);
        })
        .catch((error) => {
          eventQueue.onChoiceAbort?.(id);
          console.error("提交导演选项失败:", error);
        })
        .finally(() => {
          if (eventQueue.directorAnswer.value === id) eventQueue.directorAnswer.value = null;
        });
      clearScreenshot();
      if (files.length) attachments.value = [];
      text.value = "";
      return;
    }
    if (choices?.inScene) return;
    const directorInteraction = afterScene || !!choices;
    const unit = o?.trackDirectorUnit && !gameStore.runningScript && !trimmed.startsWith("/")
      ? crypto.randomUUID()
      : undefined;
    if (unit) eventQueue.chatUnit.value = {id: unit, generated: false, closing: false};
    eventQueue.directorChoices.value = null;
    gameStore.appendGameMessage({
      type: "message",
      displayName: gameStore.userName,
      content:
        trimmed || t("game.dialog.sentFiles", { names: files.map((f) => f.name).join("、") }),
    });

    // 剧本模式提交给引擎，否则走自由对话
    if (gameStore.runningScript) {
      lastSent.value = null;
      const script = gameStore.runningScript;
      const wasChoice = script.choices.length > 0;
      invoke("script_submit_input", { input: trimmed })
        .then(() => {
          script.choices = [];
          if (script.freeDialogueInfo.isFreeDialogue) {
            script.freeDialogueInfo.currentRound++;
          }
        })
        .catch((error) => {
          console.error("发送脚本输入失败:", error);
          gameStore.currentStatus = "input";
          uiStore.showNotification({
            type: "warning",
            title: t(wasChoice ? "game.dialog.choiceRequired" : "game.dialog.inputNotAllowed"),
            message: String(error),
            skipTipsCheck: true,
          });
        });
    } else {
      lastSent.value = { text: trimmed, screenshot, attachments: files };
      hasActiveTurn.value = true;
      invoke("send_chat_message", {
        text: trimmed,
        directorUnit: unit,
        directorInteraction,
        screenshotBase64: screenshot,
        attachments: files.map((f) => f.path),
      })
        .then(() => {
          if (unit && eventQueue.chatUnit.value?.id !== unit) eventQueue.onUnitAbort?.(unit);
        })
        .catch((error) => {
          if (unit) {
            if (eventQueue.chatUnit.value?.id !== unit) return;
            eventQueue.chatUnit.value = null;
            if (!eventQueue.directorChoices.value) eventQueue.directorChoices.value = choices;
          }
        uiStore.showNotification({
          type: "warning",
          title: t("game.dialog.noModelTitle"),
          message: String(error),
          skipTipsCheck: true,
        });
        console.error("发送消息失败:", error);
        // 请求没进入生成就失败：把文字与截图还回输入框，便于直接重试
        hasActiveTurn.value = false;
        suppressClear.value = true;
        restoreLastSent();
        lastSent.value = null;
        gameStore.currentStatus = "input";
        void nextTick(() => {
          suppressClear.value = false;
        });
      });
    }

    clearScreenshot();
    if (files.length) attachments.value = [];
    // 发送后解除回填保护，让后续状态切换照常清空输入框
    suppressClear.value = false;
    text.value = "";
  }

  /** 停止本轮生成：后端取消并回滚整轮台词，这里同步前端历史与输入框。 */
  async function stop() {
    // 连点防护：首次停止完成前忽略重复点击
    if (isStopping.value) return;
    isStopping.value = true;
    suppressClear.value = true;
    try {
      const lines = await invoke<GameLineInit[]>("chat_stop");
      applyRolledBackLines(lines);
      restoreLastSent();
      await nextTick();
    } catch (error) {
      console.error("停止生成失败:", error);
    } finally {
      lastSent.value = null;
      hasActiveTurn.value = false;
      suppressClear.value = false;
      isStopping.value = false;
    }
  }

  /**
   * 后端判定本轮失败并已回滚台词表：同步历史、复位状态并把本轮输入写回。
   *
   * 回填保护只覆盖状态复位那一次 watch；之后同类状态再赋值不会再清空，
   * 因此 nextTick 后即可安全恢复。
   */
  async function handleTurnFailed(lines: GameLineInit[]) {
    // 本轮已由停止入口处理过：只同步历史，不再复位状态或清空回填的输入
    if (lastSent.value === null) {
      gameStore.setGameMessages(convertInitLines(lines));
      hasActiveTurn.value = false;
      return;
    }
    suppressClear.value = true;
    try {
      applyRolledBackLines(lines);
      restoreLastSent();
      await nextTick();
    } finally {
      lastSent.value = null;
      hasActiveTurn.value = false;
      // 状态切换的 watch 在 nextTick 内已跑过（被抑制），此后同类赋值不会再清空，
      // 这里即可安全恢复，不必拖到下一次发送。
      void nextTick(() => {
        suppressClear.value = false;
      });
    }
  }

  let unlistenTurnFailed: UnlistenFn | null = null;

  // --- ASR 接线 ---
  function onAsrText(e: Event) {
    const ce = e as CustomEvent<string>;
    if (typeof ce.detail !== "string") return;
    text.value = ce.detail;
    lockAsrForDisplay(ASR_DISPLAY_MS);
  }

  const asrAutoSend = useAsrAutoSend((detail) => {
    if (text.value === detail) send();
  });
  function onAsrAutoSend(e: Event) {
    const ce = e as CustomEvent<string>;
    if (typeof ce.detail !== "string") return;
    text.value = ce.detail;
    asrAutoSend.arm(ce.detail);
  }

  onMounted(() => {
    // 输入桥：流式 partial 实时写入 + 拼接基准读取
    registerAsrInputBridge({
      getText: () => text.value,
      setText: (v) => {
        text.value = v;
      },
    });
    window.addEventListener("asr-text", onAsrText);
    window.addEventListener("asr-send", onAsrAutoSend);
    listen<{ lines: GameLineInit[] }>("chat:turn_failed", (e) => {
      void handleTurnFailed(e.payload?.lines ?? []);
    }).then((fn) => {
      unlistenTurnFailed = fn;
    });
  });

  onUnmounted(() => {
    window.removeEventListener("asr-text", onAsrText);
    window.removeEventListener("asr-send", onAsrAutoSend);
    unlistenTurnFailed?.();
  });

  return {
    text,
    isComposing,
    isSending,
    hasDraft,
    capsuleOpacity,
    stashDraft,
    send: () => send(),
    sendChoice,
    stop,
  };
}
