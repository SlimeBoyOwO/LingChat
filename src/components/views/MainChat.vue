<template>
  <div class="main-box">
    <!-- 主界面始终渲染，加载动画期间在后台初始化 -->
    <!-- 摄影截图瞬间隐藏界面层，只留背景与角色；display: contents 不影响布局 -->
    <div class="contents" :class="{ invisible: directorStore.photoCapturing }">
      <FreeModeTools />
      <div class="main-status-panel">
        <div class="main-status-row">
          <StatusInfoBar />
        </div>
        <FullAccessWarning />
      </div>
    </div>
    <GameBackground></GameBackground>
    <!-- <GameAvatar ref="gameAvatarRef" @audio-ended="handleAudioFinished" />  -->
    <!-- 轻量模式/桌宠投影模式卸载整个角色舞台：Pixi Application、Live2D 模型与 WebGL 上下文随之释放 -->
    <!-- 信纸展开时人物整层左移让位 -->
    <GameRolesStage
      v-if="!uiStore.liteMode && !uiStore.petMode"
      ref="gameAvatarRef"
      class="transition-transform duration-500 ease-out"
      :class="{ 'translate-x-[max(-20vw,-300px)] max-md:translate-x-0': letterStore.visible }"
      @audio-ended="handleAudioFinished"
      @audio-started="handleAudioStarted"
    />
    <div class="contents" :class="{ invisible: directorStore.photoCapturing }">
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
        <ToolActivityStatus
          v-if="!(gameStore.runningScript && gameStore.runningScript.isRunning)"
        />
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
    </div>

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
import {
  computed,
  defineAsyncComponent,
  onMounted,
  onUnmounted,
  ref,
  watch,
  watchEffect,
} from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useI18n } from "vue-i18n";
import { useGameStore } from "../../stores/modules/game";
import { useUIStore } from "../../stores/modules/ui/ui";
import { useSettingsStore } from "../../stores/modules/settings";
import { useLetterStore } from "../../stores/modules/letter";
import { dialogueMerge } from "@/core/events/dialogue-merge";
import { submitPlayerText } from "@/composables/chat/useChatInput";
import { setInputHasText } from "@/composables/useCanDeliver";
import {
  PET_ADVANCE_EVENT,
  PET_EXITED_EVENT,
  PET_INPUT_TEXT_EVENT,
  PET_SEND_EVENT,
} from "@/components/pet/petMirror";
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
import { useDirectorStore } from "@/stores/modules/director";

// 公式与代码高亮库较大，信纸按需加载
const LetterPaper = defineAsyncComponent(() => import("../game/standard/LetterPaper.vue"));

const LOADING_STORAGE_KEY = "lingchat_loading_shown";

let loadingShownThisSession = false;

const { t } = useI18n();
const uiStore = useUIStore();
const gameStore = useGameStore();
const settingsStore = useSettingsStore();
const letterStore = useLetterStore();
const directorStore = useDirectorStore();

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

// 进入桌宠：主窗口隐藏冻结（不再变形/切路由），桌宠作为独立投影窗由后端创建
let petEnteredAt = 0;
const goToPetMode = async () => {
  petEnteredAt = Date.now();
  uiStore.setPetMode(true);
  try {
    await invoke("enter_pet_mode", { scale: settingsStore.pet?.scale || 1 });
  } catch (error) {
    uiStore.setPetMode(false);
    console.error("进入桌宠模式失败:", error);
  }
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

/** 把当前历史整份推给桌宠设置窗口（各窗口 store 独立，需主动同步）。 */
const emitDialogHistory = () => {
  getCurrentWindow().emit("dialog-history-changed", {
    dialogHistory: JSON.parse(JSON.stringify(gameStore.dialogHistory)),
  });
};

const petBridgeUnlisteners: (() => void)[] = [];

// 初始化游戏信息
onMounted(async () => {
  if (!showLoading.value) {
    eventQueue.resume();
  }
  if (!gameStore.initialized) {
    runInitialization();
  }

  const appWindow = getCurrentWindow();
  petBridgeUnlisteners.push(
    // 桌宠投影窗的点击/自动推进最终落回主窗口队列
    await appWindow.listen(PET_ADVANCE_EVENT, () => {
      eventQueue.continue();
    }),
    await appWindow.listen(PET_EXITED_EVENT, () => {
      uiStore.setPetMode(false);
      setInputHasText(false);
    }),
    // 桌宠输入框的发送落回主窗口：分支判定与玩家占位以这里 store 为权威
    await appWindow.listen<{ text: string; screenshotBase64: string | null }>(
      PET_SEND_EVENT,
      (event) => {
        const trimmed = event.payload?.text?.trim();
        if (!trimmed) return;
        const dialogue = gameStore.freeDialogueInfo;
        if (dialogue && !dialogue.waitingForInput) return;
        const { stageInput, choicePending, promise } = submitPlayerText(
          trimmed,
          event.payload.screenshotBase64 ?? null,
          [],
        );
        promise.catch((error) => {
          console.error("桌宠发送失败:", error);
          gameStore.currentStatus = "input";
          uiStore.showNotification({
            type: "warning",
            title: t(
              stageInput
                ? choicePending
                  ? "game.dialog.choiceRequired"
                  : "game.dialog.inputNotAllowed"
                : "game.dialog.noModelTitle",
            ),
            message: String(error),
            skipTipsCheck: true,
          });
        });
      },
    ),
    await appWindow.listen<boolean>(PET_INPUT_TEXT_EVENT, (event) =>
      setInputHasText(!!event.payload),
    ),
    // 设置窗打开时主动请求一次当前历史，只监听长度变化会漏掉初始数据
    await appWindow.listen("request-dialog-history", emitDialogHistory),
    // 任务栏还原主窗口：退出桌宠投影，避免主窗与桌宠同时在场。
    // 进入瞬间的焦点事件（点击本身、显隐窗口的焦点竞态）不算还原，留出过渡窗口
    await appWindow.onFocusChanged(({ payload: focused }) => {
      if (focused && uiStore.petMode && Date.now() - petEnteredAt > 1000) {
        console.warn("[Pet] 主窗口重新获焦，退出桌宠投影");
        void invoke("exit_pet_mode");
      }
    }),
  );
});

onUnmounted(() => petBridgeUnlisteners.forEach((unlisten) => unlisten()));

watch(
  () => gameStore.dialogHistory.length,
  () => {
    if (uiStore.petMode) emitDialogHistory();
  },
);

// 进出桌宠都清掉合并武装：投影期间调度器让位，残留武装会污染返回后的首条回复
watch(
  () => uiStore.petMode,
  () => {
    dialogueMerge.armed = false;
  },
);

const {
  onAudioStarted: handleAudioStarted,
  onAudioFinished: handleAudioFinished,
  manualTriggerContinue,
  toggleAutoMode: switchAutoMode,
} = useAutoAdvance({
  // 桌宠投影期间打字机与推进调度在桌宠窗，主窗口调度器让位（返回 null 即不调度）
  dialog: () => (uiStore.petMode ? null : gameDialogRef.value),
  mergeEnabled: true,
});
</script>

<style>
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
