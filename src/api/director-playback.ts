import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { eventQueue } from "@/core/events/event-queue";
import { useScriptEditorStore } from "@/stores/modules/script-editor";
import type { ScriptEventType } from "@/types";
import { useDirectorStore } from "@/stores/modules/director";

interface StageSignal {
  id: string;
  phase: "prepare" | "finish" | "cancel" | "release";
  cancelled: boolean;
  parallel?: boolean;
  handoff?: boolean;
}

export function initializeDirectorPlayback() {
  const window = getCurrentWindow();
  if (window.label !== "main") return;
  void window.listen("director:auto-story", () => {
    void useDirectorStore().loadAutoStory();
  });
  void window.listen<{ id: string; event: ScriptEventType }>(
    "director:environment",
    ({ payload }) => {
      eventQueue.applyDirectorEnvironment(payload.id, payload.event);
    },
  );
  void window.listen<StageSignal>("director:stage", async ({ payload }) => {
    const { id, phase, cancelled, parallel, handoff } = payload;
    if (phase === "cancel") {
      eventQueue.cancelDirector(id);
      return;
    }
    if (phase === "release") {
      eventQueue.releaseDirector(id);
      return;
    }
    const error =
      phase === "prepare"
        ? useScriptEditorStore().previewing
          ? "编辑器试玩期间不能插播"
          : handoff
            ? await eventQueue.beginStory(id)
            : eventQueue.beginDirector(id, parallel)
        : await eventQueue.finishDirector(id, cancelled);
    try {
      await invoke("director_stage_ack", {
        id,
        phase: phase === "prepare" ? "ready" : "finished",
        error,
      });
    } catch (err) {
      eventQueue.releaseDirector(id);
      console.warn("导演播放回执已失效:", err);
    }
  });
}
