<template>
  <router-view />
  <!-- 全局路由切换黑屏遮罩（详细说明见 useRouteFade）。
       需留在 #app 内：useZoom 会在此挂 transform scale，fixed inset-0 才精确铺满窗口 -->
  <RouteFadeMask />
  <!-- macOS 无边框窗口：顶部拖拽区（配合 Overlay 红绿灯）。仅在 macOS 主窗口挂载，
       其余窗口 / Windows / Linux / 移动端不渲染，避免影响既有拖动与点击。 -->
  <div v-if="isMacOverlayWindow" class="mac-drag-region" data-tauri-drag-region></div>
  <!-- 内置光标特效：teleport 到 body，避免 #app 上的整体缩放（transform: scale）导致坐标偏移。
       默认走 useCursorFx（ba-click-fx，覆盖层由库自己挂在 body 下），仅在选择内置实现时挂载。
       与新版引擎共用同一个门控：只在主窗口的主界面启用，桌宠/气泡/投屏/日志等窗口不挂 -->
  <Teleport to="body">
    <CursorEffects v-if="legacyCursorFxActive" />
  </Teleport>

  <!-- 全局通知组件（直接从 uiStore 读取状态） -->
  <!-- 与桌宠专用通知组件区分开 -->
  <!-- 弹窗类组件仅主窗口挂载：日志等独立窗口复用 App.vue，不重复弹出 -->
  <Notification v-if="isMainWindow" />
  <AchievementToast v-if="isMainWindow" />
  <AdventureUnlockNotify v-if="isMainWindow" />
  <AppDialog v-if="isMainWindow" />

  <!-- 全局背景音乐层：主窗口常驻，不随路由卸载，故 /chat ↔ /pet 切换时 BGM 不中断。
       必须按窗口门控：设置窗与日志窗也复用 App.vue，且各自注册了 script:music 监听。 -->
  <BgmLayer v-if="isMainWindow" />
</template>

<script setup lang="ts">
import { computed, onUnmounted } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useSettingsStore } from "./stores/modules/settings";
import { useUIStore } from "./stores/modules/ui/ui";
import CursorEffects from "./components/effects/CursorEffects.vue";
import RouteFadeMask from "./components/ui/RouteFadeMask.vue";
import Notification from "./components/ui/Notification.vue";
import AchievementToast from "./components/ui/AchievementToast.vue";
import AdventureUnlockNotify from "./components/ui/AdventureUnlockNotify.vue";
import AppDialog from "./components/ui/AppDialog.vue";
import BgmLayer from "./components/ui/BgmLayer.vue";
import { useAsrInput } from "./composables/asr";
import { useCanDeliver } from "./composables/useCanDeliver";
import { useZoom } from "./composables/useZoom";
import { useSedentaryReminder } from "./composables/useSedentaryReminder";
import { useAppBootstrap } from "./composables/app/useAppBootstrap";
import { useCastMirror } from "./composables/app/useCastMirror";
import { usePetMirror } from "./composables/app/usePetMirror";
import { usePetSettingsSync } from "./composables/app/usePetSettingsSync";
import { useCloseConfirm } from "./composables/app/useCloseConfirm";
import { cursorFxBaAvailable, useCursorFx } from "./composables/app/useCursorFx";
import { useDevToolsVisibility } from "./composables/app/useDevToolsVisibility";
import { useFullscreenHotkey } from "./composables/app/useFullscreenHotkey";
import { useAccentColor } from "./composables/app/useAccentColor";
import { useGlobalFont } from "./composables/app/useGlobalFont";
import { useMacTitlebar } from "./composables/app/useMacTitlebar";
import { useMobileViewport } from "./composables/app/useMobileViewport";
// ─── 窗口标识 ────────────────────────────────────────
// 仅主窗口挂载全局弹窗（通知/成就/对话确认），日志窗口等复用 App.vue 的窗口不弹
const windowLabel = getCurrentWindow().label;
const isMainWindow = windowLabel === "main";
const isPetWindow = windowLabel === "pet";

const settingsStore = useSettingsStore();

// 托盘还原主窗口后退出轻量模式，角色舞台随之重新挂载（仅主窗口）
const uiStore = useUIStore();
let unlistenLiteModeExit: UnlistenFn | null = null;
if (isMainWindow) {
  listen("lite-mode:exit", () => uiStore.setLiteMode(false)).then((unlisten) => {
    unlistenLiteModeExit = unlisten;
  });
}
onUnmounted(() => unlistenLiteModeExit?.());
// 光标特效只在主界面提供：桌宠/投屏/日志/TODO 小组件是独立窗口，
// 这些场景既没有视线内的鼠标操作，也没必要保留覆盖层与 WebGL 上下文
const cursorFxEnabled = computed(() => isMainWindow);
// 选到内置实现，或新版引擎初始化失败时，回退到内置的 Canvas2D 特效
const legacyCursorFxActive = computed(
  () =>
    cursorFxEnabled.value &&
    (settingsStore.cursorEffectEngine === "legacy" || !cursorFxBaAvailable.value),
);

// ─── 全局单例 composables（仅在此处调用一次以激活）──────────
// 光标特效（新版，库自带 body 覆盖层）
useCursorFx(() => cursorFxEnabled.value);
// 激活主动对话投放条件上报：仅主窗口（事件队列与输入门控的权威所在）
if (isMainWindow) {
  useCanDeliver();
}
// 激活 Ctrl+滚轮 UI 全局缩放
useZoom();
// 久坐提醒（仅主窗口）：定时器内部没有窗口标签判断，不 gate 的话每个挂载 App.vue
// 的窗口都会各起一份，重复播提醒音并重复弹系统通知
if (isMainWindow) {
  useSedentaryReminder();
}
// ASR 全局初始化（主窗口与桌宠投影窗各一次）：auto_listen 能量监测门控 + 事件监听。
// useAsrInput 状态是模块级单例，GameDialog / ChatInput（桌宠）的 mic 按钮
// 与这里共享同一会话。
if (isMainWindow || isPetWindow) {
  useAsrInput();
}
// 桌宠设置副窗的设置改动广播：主窗口应用后退出桌宠时听感/配置不脱节
if (isMainWindow) {
  usePetSettingsSync();
}

// ─── 应用外壳关注点（各 composable 头部有详细说明）───────────
// 注意：调用顺序即 onMounted 注册顺序，启动初始化需先于移动端视口与关闭确认。
useAppBootstrap();
useMobileViewport();
useCloseConfirm();

useGlobalFont();
useAccentColor();
useDevToolsVisibility();
useCastMirror();
usePetMirror();
useFullscreenHotkey();

// macOS 无边框标题栏顶部安全区；返回的 isMacOverlayWindow 供模板决定是否渲染拖拽区
const { isMacOverlayWindow } = useMacTitlebar();
</script>

<style>
:root {
  /*全局变量*/
  --menu-max-width: 1100px;
  --menu-max-width-half: 550px;
}

/* 拖拽区覆盖整个窗口顶部，让无边框窗口（Overlay 标题栏）仍可用鼠标拖动。
   macOS Overlay 下红绿灯悬浮于左上角，拖拽区避开红绿灯区域，防止误触窗口按钮。 */
.mac-drag-region {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  height: 20px;
  /* 红绿灯(约 70px 宽)占据左上角，拖拽区从左 80px 起，避免抢走窗口按钮的点击 */
  margin-left: 80px;
  z-index: 60;
  cursor: default;
  -webkit-app-region: drag;
  pointer-events: auto;
}

/* 全局样式和字体 */
body,
html {
  margin: 0;
  padding: 0;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: transparent;
}

#app {
  /* 视口口径统一为动态视口（dvw/dvh，iOS 全屏态下 dvw 横屏自动排除左右安全区、dvh 竖屏含上下安全区）：
     #app 铺满整个视觉视口（含状态栏/Home 指示器区域），使各屏壁纸全出血显示；
     安全区内缩由各边缘元素通过 env(safe-area-inset-*)（桌面/Android 桌面为 0px，零回归）自行处理——
     已在全局提供 --safe-area-inset-* 变量与 .pt-safe/.pb-safe 工具类（见 base.css）。 */
  position: fixed;
  top: 0;
  left: 0;
  width: 100dvw;
  height: 100dvh;
}
</style>
