import type { IEventProcessor } from "../event-processor";
import type { ScriptNarrationEvent } from "../../../types";
import { dialogueMerge } from "../dialogue-merge";
import { useGameStore } from "../../../stores/modules/game";
import { useUIStore } from "../../../stores/modules/ui/ui";

export default class NarrationProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === "narration";
  }

  async processEvent(event: ScriptNarrationEvent): Promise<void> {
    const gameStore = useGameStore();
    const uiStore = useUIStore();

    // 旁白不参与台词合并：清掉武装并标记当前展示不是角色对话
    dialogueMerge.armed = false;
    dialogueMerge.displayedKind = "narration";
    dialogueMerge.displayedRoleId = -1;

    // 更新游戏状态
    gameStore.currentStatus = "responding";
    uiStore.showCharacterLine = event.text;

    if (event.displayName) {
      uiStore.showCharacterTitle = event.displayName;
    } else {
      uiStore.showCharacterTitle = "";
    }
    uiStore.showCharacterSubtitle = "";
    uiStore.showCharacterEmotion = "";

    gameStore.appendGameMessage({
      type: "message",
      displayName: "旁白",
      content: event.text,
    });

    console.log("叙事模式执行" + event.text);
  }
}
