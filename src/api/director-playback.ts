import { watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import router from "@/router";
import { eventQueue } from "@/core/events/event-queue";
import { useDirectorStore } from "@/stores/modules/director";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useScriptEditorStore } from "@/stores/modules/script-editor";
import { getDirectorState, stopDirectorChat } from "./services/director";
import type { DirectorAgentEvent } from "./services/director";

type StageSignal = Extract<DirectorAgentEvent, { type: "stage" }>;

interface Stage {
  id: string;
  step: number;
  callId: string;
  previousRole?: number | null;
  release?: () => void;
  options?: string[];
}

let stage: Stage | undefined;
const pendingReceipts = new Set<string>();

function closeStage(
  reason: "complete" | "cancelled" | "failed" | "cleared" | "replaced" | "leave",
) {
  // 清队列会同步触发监听，先解除关联以免重复收尾。
  const current = stage;
  stage = undefined;
  // 旧回执失败只能停止对应请求。离开聊天页时也要停止尚未开始播放的私聊。
  if (reason === "leave" || (current && (reason === "failed" || reason === "cleared"))) {
    void stopDirectorChat(current?.id).catch((error) => console.warn("停止导演失败:", error));
  }
  if (!current?.release) return;
  if (reason === "replaced") return current.release();
  if (reason === "cleared") return;
  const game = useGameStore();
  const director = useDirectorStore();
  if (reason !== "complete") eventQueue.clear(eventQueue.getState().paused);
  else current.release();
  const role = current.previousRole;
  game.currentInteractRoleId =
    role != null && game.presentRoleIds.includes(role) ? role : game.mainRoleId;
  // 舞台释放后才展示选项，点选和手动输入共用普通聊天入口。
  if (reason === "complete" && current.options) {
    director.choice = { id: current.id, options: current.options };
    director.open = false;
  } else director.choice = null;
}

function acknowledge(id: string, step: number, error?: string) {
  return invoke("director_stage_ack", { id, step, error });
}

// 只在抢到空闲播放边界后占用输入。等待期间普通发送与停止照常进行。
function startWhenReady() {
  if (!stage || stage.release || !eventQueue.ready.value) return;
  const current = stage;
  const game = useGameStore();
  current.previousRole = game.currentInteractRoleId;
  current.release = eventQueue.beginPlayback();
  const director = useDirectorStore();
  director.choice = null;
  if (window.innerWidth < 768) director.open = false;
  const ui = useUIStore();
  ui.showCharacterLine = "";
  ui.showCharacterMotionText = "";
  game.currentStatus = "responding";
  void acknowledge(current.id, 0).catch((error) => {
    if (stage === current && !current.step) closeStage("failed");
    console.warn("导演插播接纳失败:", error);
  });
}

async function handleStage(signal: StageSignal) {
  const { id, step, events, generation } = signal;
  const game = useGameStore();
  if (step === 0) {
    if (stage?.id === id) return;
    const calls = useDirectorStore().activeCalls;
    const call = calls[calls.length - 1];
    if (
      stage ||
      call?.tool !== "play_events" ||
      call.ok !== null ||
      generation !== game.generation ||
      game.runningScript ||
      router.currentRoute.value.path !== "/chat" ||
      useScriptEditorStore().previewing
    ) {
      await acknowledge(id, 0, "当前无法插播");
      return;
    }
    stage = { id, step, callId: call.callId };
    startWhenReady();
    return;
  }
  const current = stage;
  if (current?.id !== id || generation !== game.generation) return;
  if (!current.release || step <= current.step) return;
  current.step = step;
  for (const event of events) {
    if (event.type !== "director_choices") eventQueue.addEvent(event);
    else current.options = event.options;
  }
  const result = await eventQueue.waitForPlayback();
  if (stage !== current) return;
  await acknowledge(id, step, result === "complete" ? undefined : "播放失败或已取消");
}

// 整轮播放成功后才生成确认编号。重试沿用同一编号，避免重复推进唤醒计数。
async function completeUnit(id: string, retry = true) {
  const game = useGameStore();
  const generation = game.generation;
  const isCurrent = () =>
    generation === game.generation && router.currentRoute.value.path === "/chat";
  if (!isCurrent()) return;
  const channel = useDirectorStore().automaticChannel(isCurrent);
  try {
    await invoke("director_complete_unit", { id, generation, channel });
  } catch (error) {
    if (!isCurrent()) return;
    if (retry) return void completeUnit(id, false);
    pendingReceipts.add(id);
    if (pendingReceipts.size > 32) pendingReceipts.delete(pendingReceipts.values().next().value!);
    console.warn("导演播放完成确认失败:", error);
  }
}

// 已接纳的回答会消费选项，只有完整播放的回合才推进唤醒计数。
export function onChatTurnFinished(complete: boolean) {
  const director = useDirectorStore();
  director.choice = null;
  if (complete && director.ready && director.schedule.mode !== "manual") {
    void completeUnit(crypto.randomUUID());
  }
}

// 工具结果丢失时向后端核对，等待期间若已换场，保留新演出。
async function recoverStage() {
  const previous = stage;
  if (!previous) return;
  const state = await getDirectorState().catch(() => null);
  if (state && stage === previous && state.activeId !== previous.id) closeStage("cancelled");
}

export function initializeDirectorPlayback() {
  const main = getCurrentWindow();
  if (main.label !== "main") return;
  const game = useGameStore();
  const director = useDirectorStore();
  watch(eventQueue.ready, startWhenReady);
  watch(
    eventQueue.epoch,
    () => {
      if (stage?.release) closeStage("cleared");
    },
    { flush: "sync" },
  );
  watch(
    () => game.generation,
    () => {
      closeStage("replaced");
      pendingReceipts.clear();
      director.resetSession();
      if (router.currentRoute.value.path === "/chat") void director.loadState();
    },
    { flush: "sync" },
  );
  watch(
    () => router.currentRoute.value.path,
    (path, previous) => {
      if (previous !== "/chat" || path === "/chat") return;
      closeStage("leave");
      pendingReceipts.clear();
      director.resetSession();
    },
  );
  watch(
    () => director.schedule.mode,
    () => pendingReceipts.clear(),
  );
  watch(
    () => director.running,
    (running) => {
      if (!running) void recoverStage();
    },
  );
  const reconnect = () => {
    void recoverStage();
    for (const id of pendingReceipts) void completeUnit(id, false);
    pendingReceipts.clear();
  };
  window.addEventListener("online", reconnect);
  window.addEventListener("focus", reconnect);
  // 私聊和自动唤醒都按序分发工具消息。只接受本次演出的结果，避免迟到消息释放新演出。
  director.$onAction(({ name, args }) => {
    if (name !== "handleEvent") return;
    const [event] = args;
    if (
      event.type === "tool_result" &&
      stage?.callId === event.call_id &&
      event.tool === "play_events"
    ) {
      closeStage(event.ok ? "complete" : "cancelled");
    } else if (event.type === "stage") {
      void handleStage(event).catch((error) => {
        if (stage?.id === event.id) closeStage("failed");
        console.warn("导演播放回执已失效:", error);
      });
    }
  });
}
