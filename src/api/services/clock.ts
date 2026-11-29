import { invoke } from "@tauri-apps/api/core";

/** 游戏虚拟时钟状态，后端 `get_game_clock` / `set_game_clock` 的载荷。 */
export interface GameClockState {
  time_sense_enabled: boolean;
  use_real_time: boolean;
  fixed: boolean;
  /** 自定义基准时刻的 epoch 毫秒（按本地时区解释）。 */
  base_ms: number;
  /** 基准生效的真实时刻，用于不固定模式下的流逝叠加。 */
  anchor_ms: number;
}

/** 下发给后端的局部更新；缺省字段表示不改。 */
export interface GameClockPatch {
  time_sense_enabled?: boolean;
  use_real_time?: boolean;
  fixed?: boolean;
  base_ms?: number;
}

export function getGameClock(): Promise<GameClockState> {
  return invoke("get_game_clock");
}

export function setGameClock(patch: GameClockPatch): Promise<GameClockState> {
  return invoke("set_game_clock", { patch });
}
