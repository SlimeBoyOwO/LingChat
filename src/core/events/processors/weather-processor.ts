import type { IEventProcessor } from "../event-processor";
import type { ScriptWeatherEvent } from "../../../types";
import { useGameStore } from "../../../stores/modules/game";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { canonicalWeatherKey } from "../../../components/game/standard/particles";

export default class WeatherProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === "weather";
  }

  async processEvent(event: ScriptWeatherEvent): Promise<void> {
    const gameStore = useGameStore();
    const uiStore = useUIStore();

    gameStore.currentStatus = "presenting";
    uiStore.setWeatherEffect(canonicalWeatherKey(event.effect) ?? event.effect);
  }
}
