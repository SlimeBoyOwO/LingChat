<template>
  <div class="main-box">
    <!-- 主界面始终渲染，加载动画期间在后台初始化 -->
    <FreeModeTools />
    <Transition
      enter-active-class="transition-opacity duration-150 motion-reduce:transition-none"
      leave-active-class="transition-opacity duration-150 motion-reduce:transition-none"
      enter-from-class="opacity-0"
      leave-to-class="opacity-0"
    >
      <div
        v-if="gameDialogRef?.showGenerationProgress && !uiStore.showSettings"
        class="dialogue-generation-progress bg-brand/15 pointer-events-none absolute inset-x-0 top-0 z-[1001] h-[3px] overflow-hidden"
        role="progressbar"
        :aria-label="$t('game.dialog.waitingResponse')"
      ></div>
    </Transition>
    <div class="main-status-panel">
      <div class="main-status-row">
        <StatusInfoBar />
      </div>
      <FullAccessWarning />
    </div>
    <GameBackground></GameBackground>
    <!-- <GameAvatar ref="gameAvatarRef" @audio-ended="handleAudioFinished" />  -->
    <!-- 轻量模式卸载整个角色舞台：Pixi Application、Live2D 模型与 WebGL 上下文随之释放 -->
    <!-- 信纸展开时人物整层左移让位 -->
    <GameRolesStage
      v-if="!uiStore.liteMode"
      ref="gameAvatarRef"
      class="transition-transform duration-500 ease-out"
      :class="{ 'translate-x-[max(-20vw,-300px)] max-md:translate-x-0': letterStore.visible }"
      @audio-ended="handleAudioFinished"
      @audio-started="handleAudioStarted"
    />
    <GameDialog ref="gameDialogRef" @player-continued="manualTriggerContinue" />

    <LetterPaper v-if="letterReady" />

    <RelationGuardModal
      :visible="relationModalVisible"
      :roles="blockedRoleList"
      :me-name="meName"
      @close="closeRelationModal"
      @goto-edit="gotoRelationEdit"
    />

    <!-- 菜单按钮 -->
    <div id="menu-panel" ref="menuPanelRef">
      <ToolActivityStatus v-if="!(gameStore.runningScript && gameStore.runningScript.isRunning)" />
      <Button
        type="nav"
        icon="play"
        @click="switchAutoMode"
        :active="uiStore.autoMode"
        v-show="uiStore.showSettings !== true"
      >
        <h3 class="hidden xl:block">{{ $t("views.mainChat.auto") }}</h3>
      </Button>
      <!-- 桌宠模式依赖 Windows 透明置顶窗口，移动端不可用 -->
      <Button
        v-if="!isMobile()"
        type="nav"
        icon="character"
        @click="goToPetMode"
        v-show="uiStore.showSettings !== true"
      >
        <h3 class="hidden xl:block">{{ $t("views.mainChat.pet") }}</h3>
      </Button>
      <Button
        type="nav"
        icon="edit"
        @click="letterStore.visible ? letterStore.hide() : letterStore.open()"
        v-show="uiStore.showSettings !== true"
      >
        <h3 class="hidden xl:block">{{ $t("views.mainChat.letter") }}</h3>
      </Button>
      <Button type="nav" icon="text" @click="openSettings" v-show="uiStore.showSettings !== true">
        <h3 class="hidden xl:block">{{ $t("views.mainChat.menu") }}</h3>
      </Button>
    </div>
    <GameExtraUI />

    <!-- 导演 Agent 侧栏：右边缘把手 / 可拖拽面板，自由对话与剧本模式都可用 -->
    <DirectorSidebar />

    <!-- Android 拍照 / 相册来源选择 sheet，仅 chat 路由可见 -->
    <ImageSourcePicker />

    <!-- 首次加载过渡动画 -->
    <LoadingTransition v-if="showLoading" @complete="onLoadingComplete" />
  </div>
</template>

<script setup lang="ts">
import { getEnvConfigByKey } from "@/api/services/config";
import FreeModeTools from "@/components/tools/FreeModeTools.vue";
import StatusInfoBar from "@/components/tools/StatusInfoBar.vue";
import ToolActivityStatus from "@/components/tools/ToolActivityStatus.vue";
import { eventQueue } from "@/core/events/event-queue";
import { computed, defineAsyncComponent, onMounted, ref, watch, watchEffect } from "vue";
import { useRouter } from "vue-router";
import { useGameStore } from "../../stores/modules/game";
import { useUIStore } from "../../stores/modules/ui/ui";
import { useLetterStore } from "../../stores/modules/letter";
import { Button } from "../base";
import { GameBackground, GameDialog, GameRolesStage } from "../game/standard";
import LoadingTransition from "./LoadingTransition.vue";

import FullAccessWarning from "@/components/tools/FullAccessWarning.vue";
import ImageSourcePicker from "@/components/ui/ImageSourcePicker.vue";
import RelationGuardModal from "@/components/ui/RelationGuardModal.vue";
import { isMobile, isWindows } from "@/utils/platform";
import { useAutoAdvance } from "@/composables/chat/useAutoAdvance";
import { useRelationGuard } from "@/composables/chat/useRelationGuard";
import GameExtraUI from "../game/standard/GameExtraUI.vue";
import DirectorSidebar from "../director/DirectorSidebar.vue";

// 公式与代码高亮库较大，信纸按需加载
const LetterPaper = defineAsyncComponent(() => import("../game/standard/LetterPaper.vue"));

const LOADING_STORAGE_KEY = "lingchat_loading_shown";

let loadingShownThisSession = false;

const router = useRouter();
const uiStore = useUIStore();
const gameStore = useGameStore();
const letterStore = useLetterStore();

// 第一次用到信纸时才加载组件，之后保持挂载，收起动画才能播完
const letterReady = ref(false);
watchEffect(() => {
  if (letterStore.pages.length > 0 || letterStore.visible) letterReady.value = true;
});

// 首次加载过渡状态：仅当本次 session 未播放过且 localStorage 未标记时播放
const showLoading = ref(!loadingShownThisSession && !localStorage.getItem(LOADING_STORAGE_KEY));

function onLoadingComplete() {
  loadingShownThisSession = true;
  showLoading.value = false;
  localStorage.setItem(LOADING_STORAGE_KEY, "1");
  // 加载动画结束，恢复事件队列消费
  eventQueue.resume();
  gameStore.setLoadingComplete(true);
}

getEnvConfigByKey("display.disable_splash_animation")
  .then((setting) => {
    if (setting.value === "true" && showLoading.value) {
      onLoadingComplete();
    }
  })
  .catch(() => {
    // 读取失败（键不存在等）按默认行为播放开屏动画
  });

const goToPetMode = () => {
  router.push("/pet");
};

const gameDialogRef = ref<InstanceType<typeof GameDialog> | null>(null);
const menuPanelRef = ref<HTMLElement | null>(null);

const openSettings = async () => {
  gameStore.captureScreenshot();
  if (isWindows()) {
    (async () => {
      try {
        uiStore.toggleSettings(true);
        uiStore.setSettingsTab("text");
      } catch (e) {
        console.warn("[MainChat] settings snapshot failed:", e);
        // 失败也需打开设置，避免阻塞
        uiStore.toggleSettings(true);
        uiStore.setSettingsTab("text");
      } finally {
      }
    })();
    return;
  }
  uiStore.toggleSettings(true);
  uiStore.setSettingsTab("text");
};

const runInitialization = async () => {
  try {
    await gameStore.initializeGame();
  } catch (error) {
    console.error("[MainChat] 初始化游戏失败:", error);
    uiStore.showWarning({ title: "初始化失败", message: "请尝试重新进入自由对话" });
  }
};

// 关系就绪门：未就绪时禁用输入框、输入区上方提示条 + 引导模态
const {
  missingSide: relationMissingSide,
  blockedRoleId,
  blockedRoles,
  modalVisible: relationModalVisible,
  refresh: refreshRelationReady,
  closeModal: closeRelationModal,
} = useRelationGuard();

const blockedRoleList = computed(() =>
  blockedRoles.value.map((item) => ({
    name: gameStore.getGameRole(item.roleId)?.roleName || uiStore.showCharacterTitle,
    missingSide: item.missingSide,
  })),
);

const meName = computed(() => gameStore.userName || "我");

watch(
  [() => gameStore.mainRoleId, () => gameStore.playerRoleId],
  ([roleId]) => void refreshRelationReady(roleId),
  { immediate: true },
);

// 关闭设置后重新判定：用户很可能刚去补关系
watch(
  () => uiStore.showSettings,
  (open) => {
    if (!open) void refreshRelationReady(gameStore.mainRoleId);
  },
);

// 「去填写」：记录待处理意图（缺哪一侧），打开设置并定位到角色列表页
const gotoRelationEdit = () => {
  const roleId = blockedRoleId.value;
  if (roleId && roleId > 0) {
    const kind = relationMissingSide.value === "identity" ? "identity" : "role";
    uiStore.setPendingRelationGuide({ kind, roleId });
  }
  closeRelationModal();
  uiStore.toggleSettings(true);
  uiStore.setSettingsTab("character");
};

// 初始化游戏信息
onMounted(() => {
  if (!showLoading.value) {
    eventQueue.resume();
  }
  if (!gameStore.initialized) {
    runInitialization();
  }
});

const {
  onAudioStarted: handleAudioStarted,
  onAudioFinished: handleAudioFinished,
  manualTriggerContinue,
  toggleAutoMode: switchAutoMode,
} = useAutoAdvance({
  dialog: () => gameDialogRef.value,
  mergeEnabled: true,
});
</script>

<style>
@reference "tailwindcss";

.main-box {
  position: absolute;
  height: 100%;
  width: 100%;
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
  align-items: center;
  overflow: hidden;
}

/* 提示离场后恢复进度条；右上角的工具状态只在 xl 宽度显示。 */
body:has(> [data-notification-source="tool-call"]) .dialogue-generation-progress {
  display: none;
}

.main-box:has([data-tool-activity]) .dialogue-generation-progress {
  @variant xl {
    display: none;
  }
}

.dialogue-generation-progress::before,
.dialogue-generation-progress::after {
  content: "";
  position: absolute;
  inset: 0;
  background: var(--accent-color);
  transform-origin: left;
  animation: dialogue-scan-first 1.75s linear infinite;
}

.dialogue-generation-progress::after {
  animation-name: dialogue-scan-second;
}

@keyframes dialogue-scan-first {
  0% {
    transform: translateX(0) scaleX(0);
  }
  14.29% {
    transform: translateX(0) scaleX(0.25);
  }
  57.14% {
    transform: translateX(75%) scaleX(0.25);
  }
  71.43%,
  100% {
    transform: translateX(100%) scaleX(0);
  }
}

@keyframes dialogue-scan-second {
  0%,
  37.14% {
    transform: translateX(0) scaleX(0);
  }
  51.43% {
    transform: translateX(0) scaleX(0.2941);
  }
  85.71% {
    transform: translateX(70.59%) scaleX(0.2941);
  }
  100% {
    transform: translateX(100%) scaleX(0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .dialogue-generation-progress::before {
    animation: none;
  }
  .dialogue-generation-progress::after {
    display: none;
  }
}

.main-status-panel {
  position: fixed;
  top: calc(15px + var(--safe-area-inset-top));
  left: 50%;
  z-index: 1001;
  display: flex;
  width: min(44rem, calc(100vw - 2rem));
  transform: translateX(-50%);
  flex-direction: column;
  align-items: center;
  gap: 8px;
  pointer-events: none;
}

.main-status-row {
  display: flex;
  /* 窄屏隐藏时间、天气时，仍为两侧导航按钮保留第一行。 */
  min-height: 48px;
  align-items: center;
  justify-content: center;
}

#menu-panel {
  display: flex;
  position: fixed;
  top: calc(15px + var(--safe-area-inset-top));
  right: 20px;
  z-index: 1000;
}
</style>
