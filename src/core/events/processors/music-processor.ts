import type { IEventProcessor } from "../event-processor";
import type { ScriptMusicEvent } from "../../../types";
import { useUIStore } from "../../../stores/modules/ui/ui";

export default class MusicProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === "music";
  }

  async processEvent(event: ScriptMusicEvent): Promise<void> {
    const uiStore = useUIStore();

    // 原始路径由 BgmLayer 统一转换为播放地址
    let url = "None";

    if (event.musicPath) {
      url = event.musicPath;
      uiStore.bgMusicStoped = false;
    }

    uiStore.currentBackgroundMusic = url;
    // 播放速度：未设置时回退 1.0（原速）。music 事件可逐段调速
    uiStore.bgMusicPlaybackRate = event.playbackSpeed ?? 1;

    uiStore.bgMusicPaused = false;
  }
}
