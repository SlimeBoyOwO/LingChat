import { watch } from "vue";
import { Channel, invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import router from "@/router";
import { eventQueue } from "@/core/events/event-queue";
import { dialogueMerge } from "@/core/events/dialogue-merge";
import { useDirectorStore } from "@/stores/modules/director";
import type { DirectorAgentEvent } from "@/api/services/director";
import { useScriptEditorStore } from "@/stores/modules/script-editor";
import type { ScriptEventType } from "@/types";

interface StageSignal {
  id: string;
  phase: "prepare" | "finish" | "choice" | "cancel" | "release";
  step?: number;
  cancelled: boolean;
  parallel?: boolean;
}

export function initializeDirectorPlayback() {
  const window = getCurrentWindow();
  if (window.label !== "main") return;
  watch(() => router.currentRoute.value.path, (path, previous) => {
    if (previous !== "/chat" || path === "/chat") return;
    eventQueue.discardDirectorChoice();
    void invoke("director_stop_chat").catch((err) => {
      console.warn("离开聊天页时停止导演失败:", err);
    });
  });
  function finishUnit(id: string, cancelled: boolean) {
    const channel = new Channel<DirectorAgentEvent>();
    channel.onmessage = (event) => {
      if (eventQueue.chatUnit.value?.id === id) useDirectorStore().handleAutomaticEvent(event);
    };
    return invoke("director_complete_unit", { id, cancelled, channel }).catch((err) => {
      console.warn("导演聊天单元结束失败:", err);
    }).finally(() => {
      if (eventQueue.chatUnit.value?.id === id) eventQueue.chatUnit.value = null;
    });
  }
  eventQueue.onUnitAbort = (id) => { void finishUnit(id, true); };
  eventQueue.onChoiceAbort = (id) => {
    void invoke("director_stage_ack", { id, phase: "choice", error: "选项已失效" }).catch(() => {});
  };
  watch(
    [eventQueue.version, eventQueue.voiceBusy, () => eventQueue.chatUnit.value?.generated, () => dialogueMerge.isTyping],
    () => {
      const id = eventQueue.finishUnitIfReady();
      if (id) void finishUnit(id, false);
    },
    { flush: "post" },
  );
  void window.listen<{ id: string }>("director:unit-generated", ({ payload }) => {
    const unit = eventQueue.chatUnit.value;
    if (unit?.id === payload.id) unit.generated = true;
  });
  void window.listen("director:schedule-changed", () => { void useDirectorStore().loadState(); });
  void window.listen<{ id: string; event: ScriptEventType }>(
    "director:environment",
    ({ payload }) => {
      eventQueue.applyDirectorEnvironment(payload.id, payload.event);
    },
  );
  void window.listen<{ id: string; event: Parameters<typeof eventQueue.addDirectorEvent>[1] }>(
    "director:event",
    ({ payload }) => eventQueue.addDirectorEvent(payload.id, payload.event),
  );
  void window.listen<StageSignal>("director:stage", async ({ payload }) => {
    const { id, phase, cancelled, parallel, step } = payload;
    if (phase === "choice") {
      if (!eventQueue.openDirectorChoice(id)) eventQueue.onChoiceAbort?.(id);
      return;
    }
    if (phase === "cancel") {
      eventQueue.cancelDirector(id);
      return;
    }
    if (phase === "release") {
      eventQueue.releaseDirector(id, cancelled);
      return;
    }
    const error =
      phase === "prepare"
        ? useScriptEditorStore().previewing
          ? "编辑器试玩期间不能插播"
          : router.currentRoute.value.path !== "/chat"
            ? "请进入主聊天页后再操作舞台"
            : eventQueue.beginDirector(id, parallel)
        : await eventQueue.finishDirector(id, cancelled);
    try {
      await invoke("director_stage_ack", {
        id,
        phase: phase === "prepare" ? "ready" : `finished:${step}`,
        error,
      });
    } catch (err) {
      if (phase === "prepare" && !error) eventQueue.releaseDirector(id, true);
      console.warn("导演播放回执已失效:", err);
    }
  });
}
