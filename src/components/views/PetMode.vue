<template>
  <div
    id="pet-app"
    :style="appStyleVars"
    class="relative flex h-dvh w-(--app-width) flex-col items-center overflow-hidden bg-transparent transition-none select-none"
  >
    <DragArea :isDragging="isDragging">
      <div
        ref="avatarContainer"
        class="flex shrink-0 items-center justify-center bg-transparent"
        :style="{ width: 'var(--avatar-size)', height: 'var(--avatar-size)' }"
        @pointerdown="handleAvatarPress"
      >
        <GameRolesStage
          @avatar-click="handleAvatarClick"
          @open-settings="handleOpenSettings"
          @switch-auto-mode="handleSwitchAutoMode"
          @exit-pet-mode="handleExitPetMode"
          @audio-ended="handleAudioFinished"
          @audio-started="handleAudioStarted"
        />
      </div>
    </DragArea>

    <!-- 对话/输入带：空闲态也常驻预留高度，鼠标在桌宠下方悬停即可召唤输入框 -->
    <div
      ref="contentContainer"
      class="flex w-full shrink-0 flex-col items-center bg-transparent"
      :style="{ minHeight: px(CHAT_BAND_MIN_H_BASE) }"
    >
      <PetChatBox
        ref="chatBoxRef"
        :visible="speaking || showInput"
        :speaking="speaking"
        :line="uiStore.showCharacterLine"
        :line-id="currentLineId"
        :title="uiStore.showCharacterTitle"
        :subtitle="uiStore.showCharacterSubtitle"
        :emotion="uiStore.showCharacterEmotion"
        :speed="uiStore.typeWriterSpeed"
        :instant="instant"
        :max-height="dialogMaxHeight"
        @drained="onLineDrained"
        @advance="handleAdvanceClick"
      />
    </div>

    <!-- 信纸未读提示：贴在头像右上，不占内容带高度，窗口尺寸不受影响 -->
    <PetLetterHint ref="letterHintRef" />
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, provide, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow, currentMonitor } from "@tauri-apps/api/window";

import { useGameStore } from "@/stores/modules/game";
import { useSettingsStore } from "@/stores/modules/settings";
import { useUIStore, type NotificationType } from "@/stores/modules/ui/ui";
import { useAutoAdvance } from "@/composables/chat/useAutoAdvance";
import { useDialogAdvance } from "@/composables/chat/useDialogAdvance";
import { usePetSettingsSync } from "@/composables/app/usePetSettingsSync";

import PetChatBox from "../pet/PetChatBox.vue";
import PetLetterHint from "../pet/PetLetterHint.vue";
import { clearLetterHint, letterHintPhase } from "../pet/letterHint";
import DragArea from "../pet/DragArea.vue";
import GameRolesStage from "../pet/GameRolesStage.vue";
import { PET_ANIMATION_KEY, createPetAnimationController } from "../pet/animation/controller";
import { unlockAchievement } from "@/api/services/achievement";
import { useFileDrop } from "../pet/useFileDrop";
import {
  AVATAR_BAND_BASE,
  CHAT_BAND_MIN_H_BASE,
  DIALOG_MAX_BASE,
  NOTIFICATION_MAX_BASE,
  PET_SPECTRUM_TOP_PAD_BASE,
  WINDOW_WIDTH_BASE,
} from "../pet/constants";
import {
  PET_ADVANCE_EVENT,
  PET_MIRROR_EVENT,
  PET_SHOWN_EVENT,
  type PetMirror,
} from "../pet/petMirror";

const gameStore = useGameStore();
const settingsStore = useSettingsStore();
const uiStore = useUIStore();

const { isDragging } = useFileDrop();

const avatarContainer = ref<HTMLElement | null>(null);
const contentContainer = ref<HTMLElement | null>(null);
const chatBoxRef = ref<InstanceType<typeof PetChatBox> | null>(null);
const letterHintRef = ref<InstanceType<typeof PetLetterHint> | null>(null);

// --- 投影镜像 ---
// 桌宠窗不消费 ai:reply：台词/状态/角色全部来自主窗口经 Rust 中继的镜像。
const currentLineId = ref(0);
const drainedLineId = ref(0);
const mirrorQueueLength = ref(0);
// 整句复现只给播种镜像用：那是「主窗口当前已经显示到哪」的快照，重播一遍反而和主界面脱节。
// 实时镜像一律走正常打字机。
const instant = ref(false);
// 播种是异步读的，等它回来时实时镜像可能已经跑到前面了，此时旧快照必须作废
let liveMirrorApplied = false;

const applyMirror = async (m: PetMirror, fromSeed = false) => {
  if (fromSeed) {
    if (liveMirrorApplied) return;
    instant.value = m.line.trim() !== "";
  } else {
    liveMirrorApplied = true;
    instant.value = false;
  }
  gameStore.currentStatus = m.status as typeof gameStore.currentStatus;
  gameStore.thinkingLength = m.thinkingLength;
  mirrorQueueLength.value = m.queueLength;
  // 先写号再写台词：渲染 watch 是 post-flush，读到的号必须是这一句的
  currentLineId.value = Number(m.lineId) || 0;
  uiStore.showCharacterLine = m.line;
  uiStore.showCharacterTitle = m.title;
  uiStore.showCharacterSubtitle = m.subtitle;
  uiStore.showCharacterEmotion = m.emotion;
  uiStore.currentAvatarAudio = m.avatarAudio ?? "None";
  settingsStore.setTextSpeed(m.textSpeed);
  uiStore.notification = {
    ...uiStore.notification,
    ...m.notification,
    type: m.notification.type as NotificationType,
  };

  gameStore.userName = m.playerName;
  gameStore.presentRoleIds = [...m.presentRoleIds];
  gameStore.currentInteractRoleId = m.currentRoleId;
  for (const roleId of m.presentRoleIds) {
    if (roleId !== m.currentRoleId) void gameStore.getOrCreateGameRole(roleId);
  }
  if (m.currentRoleId > 0) {
    const role = await gameStore.getOrCreateGameRole(m.currentRoleId);
    role.emotion = m.roleEmotion;
    role.originalEmotion = m.roleOriginalEmotion;
  }
};

let seedRetryTimer: number | undefined;

const seedMirror = async () => {
  try {
    const m = await invoke<PetMirror | null>("pet_get_mirror");
    if (m) await applyMirror(m, true);
  } catch (error) {
    console.warn("读取桌宠镜像失败:", error);
  }
};

// 复用再显示时 webview 不重新挂载：归零本地状态并重新播种。
// 播种句整句 instant 复现：主窗口当前显示什么桌宠就显示什么；
// 若本轮已结束，等用户点一下再收回（见 handleAdvanceClick）
const resetForShown = async () => {
  lineDismissed.value = false;
  roundActive.value = false;
  escSuppressed.value = false;
  liveMirrorApplied = false;
  instant.value = false;
  uiStore.showCharacterLine = "";
  uiStore.currentAvatarAudio = "None";
  // 回主对话看过信纸才算读掉，重新进桌宠不带着上次的未读标记
  clearLetterHint();
  await seedMirror();
  // 主窗口镜像上报与窗口显示存在竞态，补一次重试播种
  if (seedRetryTimer !== undefined) window.clearTimeout(seedRetryTimer);
  seedRetryTimer = window.setTimeout(() => void seedMirror(), 300);
};

// --- 三态：空闲 / 输入 / 说话 ---
// 说话态 = 有正在展示的台词；本轮播完（状态回 input、队列清空、当前句已显示完整）即收回。
const lineDismissed = ref(false);
const speaking = computed(() => uiStore.showCharacterLine.trim() !== "" && !lineDismissed.value);
// 输入态悬停驱动：鼠标在桌宠窗内且空闲即显示；Esc 暂压到鼠标移出
const hovered = ref(false);
const escSuppressed = ref(false);
const showInput = computed(
  () =>
    hovered.value && !escSuppressed.value && !speaking.value && gameStore.currentStatus === "input",
);

// 回合活跃标记：只有「本轮播完」才自动收句，空闲播种的残留台词不自动收
const roundActive = ref(false);
watch(
  [() => gameStore.currentStatus, mirrorQueueLength, drainedLineId],
  ([status, queueLength]) => {
    if (status !== "input") {
      roundActive.value = true;
      return;
    }
    if (roundActive.value && queueLength === 0 && drainedLineId.value === currentLineId.value) {
      lineDismissed.value = true;
      roundActive.value = false;
    }
  },
);

// --- 动画管线 ---
// 页面负责组装：创建控制台并提供给舞台注册动画目标，再把各触发器的状态机接到控制台。
const petAnimation = createPetAnimationController({
  // Live2D 模型自带触摸动作：果冻类动画在开关关闭时直接不参与仲裁
  gate: (template, target) =>
    !(
      template.tag === "jelly" &&
      target.isModelRendering() &&
      settingsStore.pet.live2dClickJelly === false
    ),
});
provide(PET_ANIMATION_KEY, petAnimation);

// 按压触发器：按下进入 down，松手回到 up；松手时播一次回弹
type PressState = "up" | "down";
const pressTrigger = petAnimation.registerTrigger<PressState>({
  id: "pointer-press",
  priority: 100,
  initial: "up",
  states: {
    down: { animation: "press", mode: "hold" },
    up: { animation: "release", mode: "oneshot" },
  },
});

// 拖拽走原生窗口拖曳，webview 收不到 pointerup，用「窗口停止移动」兜底松手
let releaseTimer: number | undefined;

const handleAvatarPress = (event: PointerEvent) => {
  if (event.button !== 0) return;
  // 头像区域内还有设置/截图等按钮，按它们不该让角色变小
  if ((event.target as HTMLElement | null)?.closest("button")) return;
  if (speaking.value) return;
  pressTrigger.setState("down");
};

const releasePress = () => {
  if (releaseTimer !== undefined) window.clearTimeout(releaseTimer);
  releaseTimer = undefined;
  pressTrigger.setState("up");
};

const handleWindowMoved = () => {
  if (pressTrigger.state !== "down") return;
  if (releaseTimer !== undefined) window.clearTimeout(releaseTimer);
  releaseTimer = window.setTimeout(releasePress, 200);
};

// --- 几何与窗口自适应 ---
const scale = computed(() => settingsStore.pet?.scale || 1);
const px = (base: number) => `${Math.round(base * scale.value)}px`;

const appStyleVars = computed(() => ({
  "--pet-ui-scale": scale.value.toString(),
  // 面板与头像框玻璃底的浓度，见 PetChatBox / GameRoleAvatar
  "--pet-panel-alpha": String(settingsStore.pet?.panelAlpha ?? 0.84),
  "--app-width": px(WINDOW_WIDTH_BASE),
  "--avatar-size": px(AVATAR_BAND_BASE),
  "--notify-h": px(NOTIFICATION_MAX_BASE),
  // 顶部频谱留白：头像带整体下移，内容带仍贴窗口底边
  paddingTop: px(PET_SPECTRUM_TOP_PAD_BASE),
}));

const appWindow = getCurrentWindow();
const petTopCss = ref(0);
const workBottomCss = ref(0);
let layoutReady = false;

const syncLayout = async () => {
  try {
    const [pos, monitor] = await Promise.all([appWindow.outerPosition(), currentMonitor()]);
    if (!monitor) return;
    const dpr = monitor.scaleFactor || window.devicePixelRatio || 1;
    petTopCss.value = pos.y / dpr;
    workBottomCss.value = (monitor.workArea.position.y + monitor.workArea.size.height) / dpr;
    layoutReady = true;
  } catch {
    return;
  }
};

// 对话框正文上限 = 窗口下方工作区余量 - 盒内铭牌行/分隔线/留白；贴底时靠内部滚动
const CHAT_CHROME_H = 60;
const dialogMaxHeight = computed(() => {
  const fallback = DIALOG_MAX_BASE * scale.value;
  if (!layoutReady) return fallback;
  const room =
    workBottomCss.value -
    petTopCss.value -
    (PET_SPECTRUM_TOP_PAD_BASE + AVATAR_BAND_BASE) * scale.value;
  return Math.max(50 * scale.value, Math.min(fallback, room - CHAT_CHROME_H * scale.value));
});

// 内容带高度变化（打字机增高、状态切换、缩放）→ 上报窗口高度，顶边锚定不动。
// 高度过渡期间逐帧变化，按帧合并上报；窗口隐藏时不上报。
let heightReportPending = false;
const reportHeight = () => {
  if (document.hidden || heightReportPending) return;
  heightReportPending = true;
  requestAnimationFrame(() => {
    heightReportPending = false;
    if (document.hidden) return;
    const contentH = contentContainer.value?.getBoundingClientRect().height ?? 0;
    const total = (PET_SPECTRUM_TOP_PAD_BASE + AVATAR_BAND_BASE) * scale.value + contentH;
    invoke("pet_resize", { height: total }).catch(() => {});
  });
};

let resizeObserver: ResizeObserver | undefined;

watch(scale, () => {
  void invoke("set_pet_scale", { scale: scale.value }).catch(() => {});
  void nextTick(reportHeight);
});

// --- 推进状态机 ---
// 打字机在本窗，isTyping 直接读组件句柄；队列推进桥接回主窗口。
const lineTyping = computed(() => chatBoxRef.value?.isTyping ?? false);

const { continueDialog } = useDialogAdvance({
  isTyping: lineTyping,
  finishTyping: () => chatBoxRef.value?.finishTyping(),
  continueQueue: () => {
    void appWindow.emitTo("main", PET_ADVANCE_EVENT);
    return false;
  },
});

const {
  typingFinished,
  onAudioStarted: handleAudioStarted,
  onAudioFinished: handleAudioFinished,
  manualTriggerContinue,
  cancelAdvance,
  scheduleAdvance,
  toggleAutoMode: handleSwitchAutoMode,
} = useAutoAdvance({
  dialog: () => ({ isTyping: lineTyping.value, continueDialog }),
  mergeEnabled: false,
});

watch(currentLineId, () => {
  lineDismissed.value = false;
  // 新句立刻压住调度：打字完成信号要等本窗打字机吐完
  typingFinished.value = false;
  cancelAdvance();
});

const onLineDrained = (drainedId: number) => {
  if (!Number.isFinite(drainedId) || drainedId !== currentLineId.value) return;
  if (drainedLineId.value === drainedId) return;
  drainedLineId.value = drainedId;
  typingFinished.value = true;
  scheduleAdvance();
};

// 说话态点头像/对话框 = 推进；本轮已结束的播种句点一下收回；空闲态点 = 聚焦输入框
const handleAdvanceClick = () => {
  if (gameStore.currentStatus === "input" && mirrorQueueLength.value === 0) {
    lineDismissed.value = true;
    return;
  }
  manualTriggerContinue();
  continueDialog(true);
};

const handleAvatarClick = () => {
  if (speaking.value) {
    handleAdvanceClick();
    return;
  }
  escSuppressed.value = false;
  chatBoxRef.value?.focusInput();
};

const handleEsc = (event: KeyboardEvent) => {
  if (event.key === "Escape") {
    escSuppressed.value = true;
    (document.activeElement as HTMLElement | null)?.blur();
  }
};

// --- 悬停态 ---
// 桌面端用 Rust 全局鼠标广播（点击穿透开启后 DOM 指针事件停发）；
// 无广播的环境退回 DOM 指针事件。
// 移出后延迟收起：面板淡出需要时间，鼠标擦边回来不该闪一下
const HOVER_LEAVE_DELAY = 200;
let hoverLeaveTimer: number | undefined;

const markInside = () => {
  if (hoverLeaveTimer !== undefined) {
    window.clearTimeout(hoverLeaveTimer);
    hoverLeaveTimer = undefined;
  }
  hovered.value = true;
};

const markOutside = () => {
  if (hoverLeaveTimer !== undefined) return;
  hoverLeaveTimer = window.setTimeout(() => {
    hoverLeaveTimer = undefined;
    hovered.value = false;
    escSuppressed.value = false;
  }, HOVER_LEAVE_DELAY);
};

const syncHover = (x: number, y: number) => {
  const inside = x >= 0 && y >= 0 && x <= window.innerWidth && y <= window.innerHeight;
  if (inside) markInside();
  else markOutside();
};
const onDomPointer = () => {
  markInside();
};
const onDomLeave = () => {
  markOutside();
};
const stopDomHoverFallback = () => {
  window.removeEventListener("pointermove", onDomPointer);
  window.removeEventListener("pointerdown", onDomPointer);
  document.documentElement.removeEventListener("pointerleave", onDomLeave);
};

// --- 点击穿透命中区 ---
let lastRectsKey = "";
const reportSolidRegions = () => {
  if (document.hidden) return;
  const rects: { x: number; y: number; width: number; height: number }[] = [];
  if (avatarContainer.value) {
    const r = avatarContainer.value.getBoundingClientRect();
    rects.push({ x: r.x, y: r.y, width: r.width, height: r.height });
  }
  // 命中区跟面板实际轮廓走：预留带铺满整窗宽，整条上报会白占一块点击区
  if (speaking.value || showInput.value) {
    const r = chatBoxRef.value?.getBoxRect();
    if (r) rects.push({ x: r.x - 8, y: r.y - 8, width: r.width + 16, height: r.height + 16 });
  }
  // 信纸提示要能点掉，卡片/角标都探出头像圆框右侧，得单独报一块
  if (letterHintPhase.value !== "hidden") {
    const r = letterHintRef.value?.getBoxRect();
    if (r) rects.push({ x: r.x, y: r.y, width: r.width, height: r.height });
  }
  const rectsKey = JSON.stringify(rects);
  if (rectsKey === lastRectsKey) return;
  lastRectsKey = rectsKey;
  invoke("update_solid_regions", { rects }).catch(() => {
    lastRectsKey = "";
  });
};

// --- 设置同步 ---
usePetSettingsSync({ onJelly: () => petAnimation.refresh() });

const handleOpenSettings = async () => {
  try {
    await invoke("open_pet_settings", { scale: scale.value });
  } catch (error) {
    console.error("打开设置窗口时出错:", error);
  }
};

const handleExitPetMode = async () => {
  await invoke("exit_pet_mode").catch(console.error);
};

const unlisteners: (() => void)[] = [];
let hitTestInterval: number | undefined;
let placementTimer: number | undefined;

onMounted(async () => {
  unlockAchievement("first_pet_mode").catch(console.error);
  document.body.style.backgroundColor = "transparent";
  document.documentElement.style.backgroundColor = "transparent";

  window.addEventListener("pointermove", onDomPointer, { passive: true });
  window.addEventListener("pointerdown", onDomPointer, { passive: true });
  document.documentElement.addEventListener("pointerleave", onDomLeave);

  unlisteners.push(
    await appWindow.listen<PetMirror>(PET_MIRROR_EVENT, (event) => void applyMirror(event.payload)),
    await appWindow.listen(PET_SHOWN_EVENT, resetForShown),
    await appWindow.listen<{ x: number; y: number }>("pet:cursor", (event) => {
      // 收到全局广播后 DOM 事件就没用了：穿透开启后它会停发，留着反而会用陈旧位置覆盖广播
      stopDomHoverFallback();
      syncHover(event.payload.x, event.payload.y);
    }),
    // 位置当场更新：对话框高度上限要跟着窗口所在显示器走
    await appWindow.onMoved(() => {
      handleWindowMoved();
      if (placementTimer !== undefined) window.clearTimeout(placementTimer);
      placementTimer = window.setTimeout(() => void syncLayout(), 120);
    }),
  );

  window.addEventListener("pointerup", releasePress);
  window.addEventListener("mouseup", releasePress);
  window.addEventListener("keydown", handleEsc);

  await syncLayout();
  await seedMirror();
  reportHeight();

  resizeObserver = new ResizeObserver(() => reportHeight());
  if (contentContainer.value) resizeObserver.observe(contentContainer.value);

  hitTestInterval = window.setInterval(reportSolidRegions, 100);
});

onUnmounted(() => {
  document.body.style.backgroundColor = "";
  document.documentElement.style.backgroundColor = "";
  window.removeEventListener("pointerup", releasePress);
  window.removeEventListener("mouseup", releasePress);
  window.removeEventListener("keydown", handleEsc);
  stopDomHoverFallback();
  unlisteners.forEach((unlisten) => unlisten());
  if (hitTestInterval !== undefined) window.clearInterval(hitTestInterval);
  if (seedRetryTimer !== undefined) window.clearTimeout(seedRetryTimer);
  if (placementTimer !== undefined) window.clearTimeout(placementTimer);
  if (releaseTimer !== undefined) window.clearTimeout(releaseTimer);
  if (hoverLeaveTimer !== undefined) window.clearTimeout(hoverLeaveTimer);
  resizeObserver?.disconnect();
  petAnimation.dispose();
});
</script>

<style scoped>
#pet-app {
  position: relative;
  width: 100vw;
  height: 100dvh;
  overflow: hidden;
}
</style>
