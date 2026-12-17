/** 抚摸音效：Live2D 与静态立绘共用同一套声音、音阶走向与节奏，音量挂气泡音效总线。 */

import { useSettingsStore } from "@/stores/modules/settings";

/** 抚摸音效的播放间隔，毫秒 */
export const PET_SOUND_INTERVAL_MS = 300;

/** 粒子的间距，CSS 像素。按走过的距离撒而不是按时间撒，手停下就不再冒。 */
export const PARTICLE_TRAIL_DISTANCE = 46;

/** 五声音阶的来回走向。跨度压在一个五度内，避免连着摸时越摸越尖。 */
const PET_SOUND_RATES = [1, 1.1225, 1.2599, 1.4983, 1.2599, 1.1225];

const PET_SOUND_URL = `${import.meta.env.BASE_URL}audio/pet.mp3`;

export function createPetSound() {
  let step = 0;

  /** 每次摸都从根音起，听感一致 */
  function reset() {
    step = 0;
  }

  function play() {
    const voice = new Audio(PET_SOUND_URL);
    voice.volume = useSettingsStore().bubbleVolume / 100;
    voice.playbackRate = PET_SOUND_RATES[step % PET_SOUND_RATES.length]!;
    step += 1;
    void voice.play().catch(() => {}); // 没有用户手势时浏览器会拒绝播放，跳过这一声
  }

  return { reset, play };
}
