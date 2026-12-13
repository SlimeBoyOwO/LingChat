import { provide, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import router from "@/router";
import { chatInputKey } from "@/composables/chat/useChatInput";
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
  previousRole?: number | null;
  release?: () => void;
  options?: string[];
}

let stage: Stage | undefined;
const pendingReceipts = new Set<string>();

function closeStage(cancelled: boolean) {
  const current = stage;
  stage = undefined;
  if (!current?.release) return;
  const game = useGameStore();
  const director = useDirectorStore();
  if (cancelled) eventQueue.clear(eventQueue.getState().paused);
  else current.release();
  const role = current.previousRole;
  game.currentInteractRoleId =
    role != null && game.presentRoleIds.includes(role) ? role : game.mainRoleId;
  // 舞台释放后才展示选项，点选和手动输入共用普通聊天入口。
  if (!cancelled && current.options) {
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
    if (stage === current && !current.step) closeStage(true);
    console.warn("导演插播接纳失败:", error);
  });
}

async function handleStage(signal: StageSignal) {
  const { id, phase, step, events, generation, cancelled } = signal;
  const game = useGameStore();
  if (phase === "prepare") {
    if (stage?.id === id) return;
    if (
      stage ||
      generation !== game.generation ||
      game.runningScript ||
      router.currentRoute.value.path !== "/chat" ||
      useScriptEditorStore().previewing
    ) {
      await acknowledge(id, 0, "当前无法插播");
      return;
    }
    stage = { id, step: 0 };
    startWhenReady();
    return;
  }
  const current = stage;
  if (current?.id !== id || generation !== game.generation) return;
  if (phase === "release") return closeStage(cancelled);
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

export function provideDirectorInput(submit: (text: string) => void) {
  const director = useDirectorStore();
  provide(chatInputKey, {
    submit,
    claim: () => director.claimChoice(),
    played(historySize) {
      if (!director.ready || director.schedule.mode === "manual") return;
      // 末段可以为空，但这一轮至少要有一条实际说出口的角色回复。
      const replies = useGameStore()
        .dialogHistory.slice(historySize)
        .filter((line) => line.type === "reply");
      if (replies[replies.length - 1]?.isFinal && replies.some((line) => line.content?.trim())) {
        void completeUnit(crypto.randomUUID());
      }
    },
  });
}

// 释放通知丢失时向后端核对，等待期间若已换场，保留新演出。
async function recoverStage() {
  const previous = stage;
  if (!previous) return;
  const state = await getDirectorState().catch(() => null);
  if (state && stage === previous && state.activeId !== previous.id) closeStage(true);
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
      if (!stage?.release) return;
      stage = undefined;
      director.choice = null;
      void stopDirectorChat().catch((error) => console.warn("中止演出失败:", error));
    },
    { flush: "sync" },
  );
  watch(
    () => game.generation,
    () => {
      stage?.release?.();
      stage = undefined;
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
      closeStage(true);
      pendingReceipts.clear();
      director.resetSession();
      void stopDirectorChat().catch((error) => console.warn("停止导演失败:", error));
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
  watch(
    () => director.stage,
    (signal) => {
      if (!signal) return;
      void handleStage(signal).catch((error) => {
        if (stage?.id === signal.id) closeStage(true);
        console.warn("导演播放回执已失效:", error);
      });
    },
    { flush: "sync" },
  );
}
