import type { FallingEffect } from "../types/falling";

/**
 * 彩带的调参表。飘带是三者里最「闹」的：落得快、翻得急，
 * 自转幅度也大，读起来就是庆典现场撒下来的彩带。
 *
 * 配色刻意跨了色环，六个色相各一张精灵，同屏不会是一片同色。
 */
export const confetti: FallingEffect = {
  physics: {
    layers: [
      { share: 0.4, zMin: 0.35, zMax: 0.58, alpha: 0.7 },
      { share: 0.35, zMin: 0.58, zMax: 0.82, alpha: 0.82 },
      { share: 0.25, zMin: 0.82, zMax: 1, alpha: 0.94 },
    ],
    speedAtZ1: 96,
    sizeAtZ1: 30,
    wind: {
      base: 16,
      gust: [
        { amplitude: 14, period: 11.3 },
        { amplitude: 6, period: 4.7 },
      ],
    },
    sway: { amplitude: 22, minSpeed: 0.5, maxSpeed: 1.2 },
    spin: { minSpeed: -2.4, maxSpeed: 2.4 },
    /** 飘带又长又薄，翻面时几乎整条消失，所以翻得最快 */
    flip: { minSpeed: 1.4, maxSpeed: 3.6, minWidth: 0.1 },
    fade: { start: 0.8, endMultiplier: 0.2 },
    perMegapixel: 52,
    maxCount: 180,
  },
  sprite: {
    kind: "ribbon",
    hues: [340, 48, 200, 140, 280, 18],
    saturation: 92,
    lightFrom: 68,
    lightTo: 52,
    glow: "rgba(255, 255, 255, 0.35)",
    glowBlur: 8,
  },
};
