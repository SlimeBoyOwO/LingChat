import type { FallingEffect } from "../types/falling";

/**
 * 落叶的调参表。与樱花共用引擎，叶片比花瓣重：落得更快、自转更猛，
 * 风把整片叶子吹成一道斜线，翻面幅度也更大。
 *
 * 饱和度压在 78%：秋叶是哑光的，用花瓣那样的纯色会像塑料片。
 */
export const leaves: FallingEffect = {
  physics: {
    layers: [
      { share: 0.45, zMin: 0.3, zMax: 0.52, alpha: 0.6 },
      { share: 0.33, zMin: 0.52, zMax: 0.78, alpha: 0.74 },
      { share: 0.22, zMin: 0.78, zMax: 1, alpha: 0.88 },
    ],
    /** 中等深度约 77 像素每秒，一屏飘完约 13 秒，比樱花略快 */
    speedAtZ1: 118,
    sizeAtZ1: 34,
    wind: {
      base: 26,
      gust: [
        { amplitude: 18, period: 14.3 },
        { amplitude: 7, period: 5.9 },
      ],
    },
    sway: { amplitude: 38, minSpeed: 0.6, maxSpeed: 1.4 },
    spin: { minSpeed: -1.6, maxSpeed: 1.6 },
    /** 叶片是扁的，翻到侧面时几乎只剩一条线，最小宽度留得比花瓣更窄 */
    flip: { minSpeed: 0.8, maxSpeed: 2.2, minWidth: 0.12 },
    fade: { start: 0.74, endMultiplier: 0.15 },
    perMegapixel: 26,
    maxCount: 110,
  },
  sprite: {
    kind: "leaf",
    hues: [28, 38, 16, 46, 8],
    saturation: 78,
    lightFrom: 62,
    lightTo: 40,
    glow: "rgba(255, 170, 80, 0.35)",
    glowBlur: 8,
  },
};
