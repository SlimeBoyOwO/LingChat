/** 特效按钮的图标：背景设置页与智能音乐绑定列表共用 */
import type { Component } from "vue";
import {
  CloudDrizzle,
  CloudFog,
  CloudLightning,
  CloudRain,
  CloudSnow,
  Flower,
  Flower2,
  Leaf,
  PartyPopper,
  Ribbon,
  Snowflake,
  Sparkles,
  Sun,
} from "@lucide/vue";

const PARTICLE_ICONS: Record<string, Component> = {
  StarField: Sparkles,
  Sakura: Flower2,
  Fireworks: PartyPopper,
  BA: Sun,
  Leaves: Leaf,
  Dandelion: Flower,
  Confetti: Ribbon,
};

const WEATHER_ICONS: Record<string, Component> = {
  Drizzle: CloudDrizzle,
  Rain: CloudRain,
  Thunderstorm: CloudLightning,
  Snow: Snowflake,
  Blizzard: CloudSnow,
  Fog: CloudFog,
};

export const particleIcon = (key: string): Component => PARTICLE_ICONS[key] ?? Sparkles;
export const weatherIcon = (key: string): Component => WEATHER_ICONS[key] ?? CloudLightning;
