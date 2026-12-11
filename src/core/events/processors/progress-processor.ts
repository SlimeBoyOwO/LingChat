import { invoke } from "@tauri-apps/api/core";
import type { IEventProcessor } from "../event-processor";
import type { ScriptProgressEvent } from "../../../types";
import { useGameStore } from "../../../stores/modules/game";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { WebSocketMessageTypes } from "../../../types";

/** 两次锚点推送的最小间隔（毫秒）；章节切换时无视间隔立即推送。 */
const ANCHOR_PUSH_INTERVAL_MS = 800;

export default class ProgressProcessor implements IEventProcessor {
  private lastPushAt = 0;
  private lastChapter = "";

  canHandle(eventType: string): boolean {
    return eventType === WebSocketMessageTypes.SCRIPT_PROGRESS;
  }

  async processEvent(event: ScriptProgressEvent): Promise<void> {
    const gameStore = useGameStore();

    // 队列按阅读速度消费，播到锚点即玩家刚读完它之前的台词，
    // 因此这里记录的就是当前阅读位置，存档时据此还原精确恢复点。
    // 读档后 cursor 为 null，此时首个锚点必须立刻推送（不受节流影响）。
    const forcePush = gameStore.scriptReadCursor === null;
    gameStore.scriptReadCursor = {
      chapter: event.chapter,
      eventIndex: event.event_index,
      lineCount: event.line_count,
      vars: event.vars,
    };

    // 同步给后端：自动存档和快照需要玩家位置，引擎位置是预生成跑到的，不能用于存档。
    // 章节切换必推，其余按固定间隔节流，避免每个事件都发一次 IPC。
    const now = Date.now();
    if (
      forcePush ||
      event.chapter !== this.lastChapter ||
      now - this.lastPushAt >= ANCHOR_PUSH_INTERVAL_MS
    ) {
      this.lastChapter = event.chapter;
      this.lastPushAt = now;
      // 展示台词：倒序取最近一条有内容的角色台词/旁白（排除玩家刚发的消息）；
      // 玩家停在输入态时取上一个可用的
      const lastShown = [...gameStore.dialogHistory]
        .reverse()
        .find((m) => (m.content ?? "").trim() && m.displayName !== gameStore.userName);
      const currentLine = lastShown?.content ?? "";
      void invoke("update_read_anchor", {
        chapter: event.chapter,
        eventIndex: event.event_index,
        lineCount: event.line_count,
        varsJson: JSON.stringify(event.vars),
        currentLine: currentLine,
        background: useUIStore().currentBackground,
        presentRoleIds: [...gameStore.presentRoleIds],
      }).catch(() => {});
    }
  }
}
