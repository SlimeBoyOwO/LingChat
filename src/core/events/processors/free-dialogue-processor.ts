import type { IEventProcessor } from "../event-processor";
import { WebSocketMessageTypes, type ScriptFreeDialogueEvent } from "../../../types";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { useGameStore } from "../../../stores/modules/game";

export default class FreeDialogueProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === WebSocketMessageTypes.SCRIPT_FREE_DIALOGUE;
  }

  async processEvent(event: ScriptFreeDialogueEvent): Promise<void> {
    const gameStore = useGameStore();

    if (event.switch) {
      gameStore.freeDialogueInfo = {
        maxRounds: event.maxRounds,
        endLine: event.endLine,
        currentRound: 0,
        waitingForInput: false,
      };
    } else {
      gameStore.freeDialogueInfo = null;
      useUIStore().showPlayerHintLine = "";
    }
  }
}
