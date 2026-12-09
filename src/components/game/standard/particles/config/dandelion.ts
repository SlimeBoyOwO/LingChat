import type { FallingEffect } from "../types/falling";

/**
 * 蒲公英的调参表。种子几乎没有重量：落得极慢，横向风占主导，
 * 看上去是被风带着横着走而不是往下掉。
 *
 * 冠毛朝上、瘦果垂在下面才是它本来的姿态，所以用摇摆代替连续自转：
 * 连续自转会让种子转到任意朝向，看起来像一把旋转的伞。
 */
export const dandelion: FallingEffect = {
  physics: {
    layers: [
      { share: 0.5, zMin: 0.3, zMax: 0.55, alpha: 0.5 },
      { share: 0.32, zMin: 0.55, zMax: 0.8, alpha: 0.66 },
      { share: 0.18, zMin: 0.8, zMax: 1, alpha: 0.82 },
    ],
    /** 深度为 1 时也只有 40 像素每秒，一屏要飘半分钟 */
    speedAtZ1: 40,
    sizeAtZ1: 26,
    wind: {
      base: 38,
      gust: [
        { amplitude: 22, period: 17.1 },
        { amplitude: 9, period: 6.1 },
      ],
    },
    sway: { amplitude: 46, minSpeed: 0.3, maxSpeed: 0.8 },
    /** 只左右摇摆，最大约 26 度 */
    rock: { amplitude: 0.45, minSpeed: 0.6, maxSpeed: 1.4 },
    fade: { start: 0.7, endMultiplier: 0.3 },
    perMegapixel: 34,
    maxCount: 150,
  },
  sprite: {
    kind: "seed",
    filaments: [9, 11, 13],
    color: "#ffffff",
    glow: "rgba(255, 255, 255, 0.55)",
    glowBlur: 10,
  },
};
