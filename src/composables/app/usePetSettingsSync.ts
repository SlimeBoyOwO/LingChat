/**
 * 桌宠设置副窗 → 各窗口的设置同步。
 *
 * 各窗口 store 独立实例，设置副窗改动后广播事件，主窗口与桌宠窗各自应用。
 * 主窗口用缺省回调；桌宠窗传 onScale（重排窗口尺寸）与 onJelly（刷新动画仲裁）。
 */
import { onUnmounted } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useSettingsStore } from "@/stores/modules/settings";
import { useUIStore } from "@/stores/modules/ui/ui";

export interface PetSettingsSyncOptions {
  onScale?: (scale: number) => void;
  onJelly?: () => void;
}

export function usePetSettingsSync(o: PetSettingsSyncOptions = {}) {
  const settingsStore = useSettingsStore();
  const uiStore = useUIStore();
  const appWindow = getCurrentWindow();
  const unlisteners: (() => void)[] = [];

  void appWindow
    .listen<{ scale: number }>("pet-scale-changed", (event) => {
      const next = Number(event.payload?.scale);
      if (!Number.isNaN(next)) {
        settingsStore.pet.scale = next;
        o.onScale?.(next);
      }
    })
    .then((unlisten) => unlisteners.push(unlisten));

  void appWindow
    .listen<{ volume: number }>("pet-volume-changed", (event) => {
      const next = Number(event.payload?.volume);
      if (!Number.isNaN(next)) settingsStore.updateAudio({ characterVolume: next });
    })
    .then((unlisten) => unlisteners.push(unlisten));

  void appWindow
    .listen<{ fps: number }>("pet-live2d-fps-changed", (event) => {
      const next = Number(event.payload?.fps);
      if (!Number.isNaN(next)) settingsStore.setPetLive2dFps(next);
    })
    .then((unlisten) => unlisteners.push(unlisten));

  void appWindow
    .listen<{ enabled: boolean }>("pet-jelly-changed", (event) => {
      settingsStore.setPetLive2dClickJelly(!!event.payload?.enabled);
      o.onJelly?.();
    })
    .then((unlisten) => unlisteners.push(unlisten));

  void appWindow
    .listen<{ color: string }>("pet-accent-changed", (event) => {
      settingsStore.setPetAccentColor(String(event.payload?.color ?? ""));
    })
    .then((unlisten) => unlisteners.push(unlisten));

  void appWindow
    .listen<{ alpha: number }>("pet-panel-alpha-changed", (event) => {
      const next = Number(event.payload?.alpha);
      if (Number.isFinite(next)) settingsStore.setPetPanelAlpha(next);
    })
    .then((unlisten) => unlisteners.push(unlisten));

  void appWindow
    .listen<{ effect: string }>("background-effect-changed", (event) => {
      if (event.payload?.effect) uiStore.setBackgroundEffect(event.payload.effect);
    })
    .then((unlisten) => unlisteners.push(unlisten));

  onUnmounted(() => unlisteners.forEach((unlisten) => unlisten()));
}
