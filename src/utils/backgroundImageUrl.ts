import { convertFileSrc } from "@tauri-apps/api/core";
import defaultBackgroundUrl from "@/assets/images/default_bg.webp";

export function backgroundImageUrl(bg: string): string {
  // 设置里保存的是构建期别名（稳定标识），运行时浏览器无法解析，落到打包后的默认背景
  if (bg.startsWith("@/assets/images/default_bg")) return defaultBackgroundUrl;
  if (
    !bg ||
    bg.startsWith("http://") ||
    bg.startsWith("https://") ||
    bg.startsWith("@/") ||
    bg.startsWith("data:")
  ) {
    return bg || "";
  }
  return convertFileSrc(bg);
}
