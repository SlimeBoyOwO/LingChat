import { convertFileSrc } from "@tauri-apps/api/core";
import type { IEventProcessor } from "../event-processor";
import type { ScriptBackgroundEvent } from "../../../types";
import { useGameStore } from "../../../stores/modules/game";
import { useUIStore } from "../../../stores/modules/ui/ui";

export default class BackgroundProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === "background";
  }

  async processEvent(event: ScriptBackgroundEvent & { immediate?: boolean }): Promise<void> {
    const gameStore = useGameStore();
    const uiStore = useUIStore();

    if (!event.immediate) gameStore.currentStatus = "presenting";

    let url = "";

    if (event.imagePath) {
      try {
        // 即时背景和手动切换一样保存原路径，由展示组件转换。
        url = event.immediate ? event.imagePath : convertFileSrc(event.imagePath);
      } catch {
        url = "";
      }
    }

    uiStore.currentBackgroundTransition = (event.transition ?? 1) * 1000;
    uiStore.setCurrentBackground(url);
  }
}
