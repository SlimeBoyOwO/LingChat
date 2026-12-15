import { audioLabel } from "@/composables/useSmartMusic";
import { useUIStore } from "@/stores/modules/ui/ui";

export interface StageSnapshot {
  /** 曲名、暂停状态、播放倍速。停止或未选曲时为 null。 */
  music: [track: string, paused: boolean, playbackRate: number] | null;
  /** 未采集的舞台信息不随请求发送。 */
  weatherEffect?: string;
  backgroundEffect?: string;
  ambientTracks?: { name: string; paused: boolean }[];
  background?: string;
  presentPic?: string;
  roles?: { roleId: number; emotion: string; clothesName: string }[];
}

/** 按需采集前端舞台状态，供导演装配当前现场。 */
export function captureStageSnapshot(): StageSnapshot {
  const ui = useUIStore();
  const track = ui.currentBackgroundMusic;
  return {
    music:
      !track || track === "None" || ui.bgMusicStoped
        ? null
        : [audioLabel(track), ui.bgMusicPaused || ui.liteMode, ui.bgMusicPlaybackRate],
  };
}
