import type { IEventProcessor } from "../event-processor";
import type { ScriptChoiceEvent } from "../../../types";
import { useGameStore } from "../../../stores/modules/game";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { WebSocketMessageTypes } from "../../../types";

export default class ChoiceProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === WebSocketMessageTypes.SCRIPT_CHOICE;
  }

  async processEvent(event: ScriptChoiceEvent): Promise<void> {
    const gameStore = useGameStore();
    const uiStore = useUIStore();

    gameStore.currentChoices = event.choices;
    gameStore.currentStatus = "input";
  }
}
