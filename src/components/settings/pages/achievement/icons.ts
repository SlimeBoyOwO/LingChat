import type { Component } from "vue";
import {
  Angry,
  Archive,
  Award,
  BellRing,
  BookOpen,
  Brain,
  Cat,
  Eye,
  Gift,
  Heart,
  Map as MapIcon,
  MessageCircle,
  MessagesSquare,
  Mic,
  Moon,
  Sparkles,
  Timer,
  Trophy,
} from "@lucide/vue";

const ICONS: Record<string, Component> = {
  angry: Angry,
  archive: Archive,
  "bell-ring": BellRing,
  "book-open": BookOpen,
  brain: Brain,
  cat: Cat,
  eye: Eye,
  gift: Gift,
  heart: Heart,
  map: MapIcon,
  "message-circle": MessageCircle,
  "messages-square": MessagesSquare,
  mic: Mic,
  moon: Moon,
  sparkles: Sparkles,
  timer: Timer,
  trophy: Trophy,
};

/** 带扩展名或路径的视为图片/svg 资源 */
export function isImageIcon(icon?: string): boolean {
  return !!icon && /[./]/.test(icon);
}

/** 内置图标键名映射到 lucide 组件，未知键名回退奖杯图标 */
export function iconComponent(icon?: string): Component {
  return (icon && ICONS[icon]) || Award;
}
