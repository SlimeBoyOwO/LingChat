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
    // stop=true 或空路径都表示停掉当前 BGM：仅置空路径，由 BgmLayer 走淡出收尾，
    // 不设 bgMusicStoped（那会硬停、跳过淡变），对齐 ambient 的停止约定
    if (event.stop || !event.musicPath) {
      uiStore.currentBackgroundMusic = "None";
    } else {
      uiStore.currentBackgroundMusic = event.musicPath;
      uiStore.bgMusicStoped = false;
    }

    // 播放速度：未设置时回退 1.0（原速）。music 事件可逐段调速
    uiStore.bgMusicPlaybackRate = event.playbackSpeed ?? 1;

    // 剧本覆盖：volume 与玩家 backgroundVolume 相乘（同 ambient 单轨语义），
    // loop/fade 未设置时 null 表示沿用玩家全局偏好
    uiStore.bgMusicScriptVolume = event.volume ?? 100;
    uiStore.bgMusicOverrideLoop = event.loop ?? null;
    uiStore.bgMusicOverrideFade = event.fade ?? true;
    uiStore.bgMusicOverrideFadeIn = event.fadeIn ?? null;
    uiStore.bgMusicOverrideFadeOut = event.fadeOut ?? null;

    uiStore.bgMusicPaused = false;
  }
}
