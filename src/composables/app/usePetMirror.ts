/**
 * 桌宠投影镜像 Composable
 *
 * 桌宠窗是独立 webview，不消费 ai:reply（否则按消息到达时间显示，与主窗口
 * 的点击推进脱节）。主窗口在台词/状态/角色变化时把当前完整展示状态经 Rust
 * 中继 pet_emit_mirror 存储并广播 pet:mirror，桌宠窗直接应用——主窗口显示
 * 什么，桌宠就显示什么。只在主窗口且桌宠模式开启时上报。
 *
 * 在 App.vue 中调用一次以激活。
 */
import { watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useGameStore } from "@/stores/modules/game";
import { eventQueue } from "@/core/events/event-queue";
import type { PetMirror } from "@/components/pet/petMirror";

/** 台词序号：模块级单调发号，主窗口重挂载后不回退 */
let lineSeq = 0;

export function usePetMirror() {
  const uiStore = useUIStore();
  const gameStore = useGameStore();
  const isMainWindow = getCurrentWindow().label === "main";

  let lastMirroredLine = uiStore.showCharacterLine;
  let currentLineId = 0;
  /** 本轮是否已有台词上屏。自由对话一轮结束只把状态打回 input，store 里的末句不会清掉 */
  let lineShownThisRound = false;

  function sendMirror() {
    const status = gameStore.currentStatus;
    // 本轮上屏记账要先于桌宠模式守卫：桌宠关着的时候也得跟着状态机走，
    // 否则重新打开桌宠时上一轮的残留会被当成本轮台词
    if (status === "input") lineShownThisRound = false;
    else if (status === "responding" && uiStore.showCharacterLine.trim()) lineShownThisRound = true;

    if (!isMainWindow || !uiStore.petMode) return;
    // 只镜像「主界面此刻还在显示的台词」：回到输入态时 GameDialog 已经把台词区清空，
    // 而 store 里本轮末句还留着。照原样发出去会让桌宠窗一直挂着末句不收，
    // 退出再进桌宠时更会从存储的镜像里把末句重新播种出来。
    // thinking 态同样要拦：刚开始思考时 store 里那份残留是上一轮的，桌宠会把它当新句
    // 发号重打；本轮已经出过词的思考间隙（工具调用）主界面仍挂着这句，继续镜像。
    const line =
      status === "input" || (status === "thinking" && !lineShownThisRound)
        ? ""
        : uiStore.showCharacterLine;
    // 惰性发号：新句才推进序号，桌宠窗据此区分「这一句」与上一句。
    // 台词清空算一轮结束，记账一起清掉：否则下一轮首句只要与上一轮末句同文就拿不到新号，
    // 桌宠窗会认为「这句已经在显示了」而整句丢弃
    if (!line.trim()) {
      lastMirroredLine = "";
    } else if (line !== lastMirroredLine) {
      lastMirroredLine = line;
      currentLineId = ++lineSeq;
    }
    const mirror: PetMirror = {
      status,
      line,
      lineId: currentLineId,
      title: uiStore.showCharacterTitle,
      subtitle: uiStore.showCharacterSubtitle,
      emotion: uiStore.showCharacterEmotion,
      avatarAudio: uiStore.currentAvatarAudio,
      textSpeed: uiStore.typeWriterSpeed,
      thinkingLength: gameStore.thinkingLength,
      queueLength: eventQueue.getState().queueLength,
      playerName: gameStore.userName,
      presentRoleIds: [...gameStore.presentRoleIds],
      currentRoleId: gameStore.currentInteractRoleId ?? 0,
      roleEmotion: gameStore.currentInteractRole?.emotion ?? "",
      roleOriginalEmotion: gameStore.currentInteractRole?.originalEmotion ?? "",
      notification: {
        isVisible: uiStore.notification.isVisible,
        title: uiStore.notification.title,
        message: uiStore.notification.message,
        type: uiStore.notification.type,
      },
    };
    invoke("pet_emit_mirror", { mirror }).catch((e) => console.warn("[Pet] 上报桌宠镜像失败：", e));
  }

  watch(
    () => [
      uiStore.petMode,
      uiStore.showCharacterLine,
      uiStore.showCharacterTitle,
      uiStore.showCharacterSubtitle,
      uiStore.showCharacterEmotion,
      uiStore.showCharacterMotionText,
      uiStore.currentAvatarAudio,
      uiStore.typeWriterSpeed,
      uiStore.notification.isVisible,
      uiStore.notification.title,
      uiStore.notification.message,
      gameStore.currentStatus,
      gameStore.thinkingLength,
      gameStore.currentInteractRoleId,
      gameStore.currentInteractRole?.emotion,
      gameStore.currentInteractRole?.originalEmotion,
      gameStore.presentRoleIds.length,
      // 队列收事件/处理完一轮都会递增版本号，据此带上最新 queueLength
      eventQueue.version.value,
    ],
    sendMirror,
  );
}
