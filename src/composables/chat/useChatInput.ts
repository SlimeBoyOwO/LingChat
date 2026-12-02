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
} from "@/composables/asr";

export interface UseChatInputOptions {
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
  send: () => void;
  /** 停止本轮生成：整轮回滚台词表，并把本轮输入回填输入框 */
  stop: () => Promise<void>;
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
  const lastSent = ref<{ text: string; screenshot: string | null } | null>(null);
  /** 回填期间屏蔽「回到 input 态就清空输入框」的 watch */
  const suppressClear = ref(false);
  /** 是否正有一个用户发起的回合在跑（把用户回合与主动消息区分开，停止只对前者显示） */
  const hasActiveTurn = ref(false);
  /** 停止请求进行中：防止连点重复触发 chat_stop */
  const isStopping = ref(false);

  const isSending = computed(() => gameStore.currentStatus === "thinking" && hasActiveTurn.value);
  const hasDraft = () => text.value.trim() !== "" || isComposing.value;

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

  /** 把本轮发送的文字与截图写回输入框 */
  function restoreLastSent() {
    const sent = lastSent.value;
    if (!sent) return;
    // 常驻模式下若已预输入了下一句，用户草稿优先，不被本轮原文覆盖
    if (toValue(o?.keepDraft) && text.value.trim() !== "") return;
    text.value = sent.text;
    screenshotBase64.value = sent.screenshot;
    hasScreenshot.value = Boolean(sent.screenshot);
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

  function send() {
    const trimmed = text.value.trim();
    if (!trimmed) return;

    // 检查对话模型是否已选择
    if (!llmStore.chatProviderId) {
      uiStore.showNotification({
        type: "warning",
        title: t(o?.noModelTitleKey ?? "game.dialog.noModelTitle"),
        message: t(o?.noModelMessageKey ?? "game.dialog.noModelMessage"),
        skipTipsCheck: true,
      });
      return;
    }

    gameStore.appendGameMessage({
      type: "message",
      displayName: gameStore.userName,
      content: trimmed,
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
      lastSent.value = { text: trimmed, screenshot: screenshotBase64.value };
      hasActiveTurn.value = true;
      invoke("send_chat_message", {
        text: trimmed,
        screenshotBase64: screenshotBase64.value,
      }).catch((error) => {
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

  return { text, isComposing, isSending, hasDraft, send, stop };
}
