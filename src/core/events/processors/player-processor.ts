import type { IEventProcessor } from "../event-processor";
import type { ScriptPlayerEvent } from "../../../types";
import { dialogueMerge } from "../dialogue-merge";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "../../../stores/modules/ui/ui";

export default class PlayerProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === "player";
  }

  async processEvent(event: ScriptPlayerEvent): Promise<void> {
    const gameStore = useGameStore();
    const uiStore = useUIStore();

    dialogueMerge.armed = false;
    dialogueMerge.displayedKind = "player";
    dialogueMerge.displayedRoleId = -1;

    // 更新游戏状态显示对话
    gameStore.currentStatus = "responding";

    const displayName = event.displayName ? event.displayName : gameStore.userName;
    const displaySubtitle = event.displaySubtitle
      ? event.displaySubtitle
      : gameStore.userSubtitle || gameStore.userName;

    gameStore.appendGameMessage({
      type: "message",
      displayName: displayName,
      content: event.text,
    });

    uiStore.showCharacterTitle = displayName;
    uiStore.showCharacterSubtitle = displaySubtitle;
    uiStore.showCharacterLine = event.text;
    uiStore.showCharacterEmotion = event.emotion ? event.emotion : "";
  }
}
