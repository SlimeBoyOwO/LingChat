/**
 * 全局主题色 Composable
 *
 * 把设置里的主题色写到 <html> 的 --accent-color，同时派生渐变尾色 --accent-color-end
 * 与压在主题色上的文字色 --accent-on。留空时移除内联值，回到 variables.css 的默认青蓝。
 * 在 App.vue 中调用一次，各窗口各自应用。
 *
 * 桌宠窗与桌宠设置窗额外支持桌宠独立主题色（settings.pet.accentColor）：
 * 非空时覆盖本窗口的 --accent-color，主窗口不受影响；留空即「跟随主界面」。
 */
import { watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useSettingsStore } from "@/stores/modules/settings";

/** 预设色板，第一项为默认色；end 为开关、滑块渐变的尾色 */
export const ACCENT_PRESETS = [
  { id: "sky", color: "#79d9ff", end: "#64b5f6" },
  { id: "mint", color: "#7de0c4", end: "#3fb59c" },
  { id: "lilac", color: "#b9a6ff", end: "#8d78e8" },
  { id: "mist", color: "#a9b8e4", end: "#7c8fc8" },
  { id: "amber", color: "#f5c46b", end: "#e0983c" },
  { id: "coral", color: "#ff9f8a", end: "#e8705c" },
  { id: "sakura", color: "#f4abbc", end: "#d98aa0" },
] as const;

export const DEFAULT_ACCENT = ACCENT_PRESETS[0].color;

function parseHex(hex: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function toHex(rgb: number[]): string {
  return `#${rgb.map((c) => Math.round(c).toString(16).padStart(2, "0")).join("")}`;
}

/** 自定义颜色没有预设尾色时，取压暗两成的同色 */
function deriveEnd(rgb: [number, number, number]): string {
  return toHex(rgb.map((c) => c * 0.8));
}

/** 按相对亮度决定主题色上用深字还是白字 */
function deriveOn([r, g, b]: [number, number, number]): string {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  const luminance = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  return luminance > 0.3 ? "#1d2029" : "#ffffff";
}

/** 由主题色解析出 --accent-color / --accent-color-end / --accent-on 三个值；供局部复用。 */
export function resolveAccent(color?: string) {
  const rgb = color ? parseHex(color) : null;
  if (!rgb) {
    return {
      color: DEFAULT_ACCENT,
      end: ACCENT_PRESETS[0].end,
      on: deriveOn(parseHex(DEFAULT_ACCENT)!),
    };
  }
  const preset = ACCENT_PRESETS.find((p) => p.color === color!.toLowerCase());
  return { color: color!, end: preset?.end ?? deriveEnd(rgb), on: deriveOn(rgb) };
}

/** 桌宠独立主题色只在这两个窗口生效：桌宠窗与桌宠设置窗（建窗处见 api::pet::open_pet_settings） */
const PET_SCOPED_WINDOWS = new Set(["pet", "settings"]);

export function useAccentColor() {
  const settingsStore = useSettingsStore();
  const style = document.documentElement.style;
  const petScoped = PET_SCOPED_WINDOWS.has(getCurrentWindow().label);

  function apply() {
    // 桌宠独立色优先，空串回落到主界面主题色
    const petColor = petScoped ? (settingsStore.pet?.accentColor ?? "") : "";
    const color = petColor || settingsStore.display.accentColor;
    const rgb = color ? parseHex(color) : null;
    if (!rgb || color.toLowerCase() === DEFAULT_ACCENT) {
      style.removeProperty("--accent-color");
      style.removeProperty("--accent-color-end");
      style.removeProperty("--accent-on");
      return;
    }
    const accent = resolveAccent(color);
    style.setProperty("--accent-color", accent.color);
    style.setProperty("--accent-color-end", accent.end);
    style.setProperty("--accent-on", accent.on);
  }

  watch(() => [settingsStore.display.accentColor, settingsStore.pet?.accentColor], apply, {
    immediate: true,
  });
}
