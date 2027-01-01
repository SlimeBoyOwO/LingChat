<template>
  <div
    class="glass-stage pet-settings flex h-full w-full flex-col overflow-hidden rounded-2xl font-sans"
    :class="isDarkMode ? 'dark pet-settings-dark' : 'glass-stage-light'"
    :style="{ '--pet-panel-alpha': petPanelAlpha }"
  >
    <div
      class="pet-settings-surface flex h-full w-full flex-col overflow-hidden rounded-2xl border border-sky-200/70 backdrop-blur-2xl"
    >
      <SettingsHeader
        :isDarkMode="isDarkMode"
        @toggleTheme="toggleTheme"
        @closeWindow="closeWindow"
      />

      <nav class="flex shrink-0 gap-1 border-b border-(--rule) px-3 pt-1.5 pb-2">
        <button
          v-for="tab in tabs"
          :key="tab.key"
          type="button"
          class="flex min-w-0 flex-1 items-center justify-center gap-1.5 rounded-lg px-2 py-1.5 text-[12px] font-medium text-(--muted) transition-all duration-200 hover:bg-(--slip) hover:text-(--ink) active:scale-[0.97]"
          :class="
            activeTab === tab.key
              ? 'bg-(--stage-accent)/12 font-semibold text-(--stage-accent) shadow-sm'
              : ''
          "
          @click="activeTab = tab.key"
        >
          <component :is="tab.icon" :size="13" class="shrink-0" />
          <span class="truncate">{{ tab.label }}</span>
        </button>
      </nav>

      <main class="relative flex min-h-0 flex-1 flex-col">
        <transition name="fade-slide" mode="out-in">
          <section
            v-if="activeTab !== 'interaction'"
            key="scroll"
            class="pet-settings-body min-h-0 flex-1 overflow-y-auto scroll-smooth p-3.5"
          >
            <PetTab
              v-if="activeTab === 'pet'"
              key="pet"
              :isDarkMode="isDarkMode"
              :petScale="petScale"
              :PET_SCALE_MIN="PET_SCALE_MIN"
              :PET_SCALE_MAX="PET_SCALE_MAX"
              :petVolume="petVolume"
              :live2dFps="petLive2dFps"
              :live2dClickJelly="petLive2dClickJelly"
              :accentColor="petAccentColor"
              :mainAccentColor="mainAccentColor"
              :panelAlpha="petPanelAlpha"
              @updateScale="updateScale"
              @resetScale="resetScale"
              @updateVolume="updateVolume"
              @resetVolume="resetVolume"
              @updateLive2dFps="updateLive2dFps"
              @resetLive2dFps="resetLive2dFps"
              @updateLive2dClickJelly="updateLive2dClickJelly"
              @updateAccentColor="updateAccentColor"
              @updatePanelAlpha="updatePanelAlpha"
              @resetPanelAlpha="resetPanelAlpha"
            />
            <WindowTab v-else-if="activeTab === 'window'" key="window" :isDarkMode="isDarkMode" />
            <TodoTab v-else key="todo" :isDarkMode="isDarkMode" />
          </section>
          <section v-else key="interaction" class="flex min-h-0 flex-1 flex-col overflow-hidden">
            <SettingsHistory :light="!isDarkMode" />
          </section>
        </transition>
      </main>
    </div>

    <AppDialog />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { storeToRefs } from "pinia";
import { useAppearanceStore } from "@/stores/modules/appearance";
import { DEFAULT_ACCENT } from "@/composables/app/useAccentColor";
import { DEFAULT_SETTINGS, useSettingsStore } from "../../../stores/modules/settings";

const PET_SCALE_DEFAULT = 1.0;
const PET_SCALE_MAX = 1.3;
const PET_SCALE_MIN = 0.7;
import { useGameStore } from "../../../stores/modules/game";

// 引入 Lucide 图标
import { Ruler, Book, Cat, CheckCircle2 } from "@lucide/vue";

// 引入自定义组件
import SettingsHeader from "../components/SettingsHeader.vue";
import { PetTab, WindowTab } from "../components/tabs";
import SettingsHistory from "@/components/settings/pages/SettingsHistory.vue";
import AppDialog from "@/components/ui/AppDialog.vue";
import TodoTab from "../components/tabs/TodoTab.vue";
const PET_SCALE_EVENT = "pet-scale-changed";
const PET_VOLUME_EVENT = "pet-volume-changed";
const PET_LIVE2D_FPS_EVENT = "pet-live2d-fps-changed";
const PET_JELLY_EVENT = "pet-jelly-changed";
const PET_ACCENT_EVENT = "pet-accent-changed";
const PET_PANEL_ALPHA_EVENT = "pet-panel-alpha-changed";
const DIALOG_HISTORY_EVENT = "dialog-history-changed";
const appWindow = getCurrentWindow();
const settingsStore = useSettingsStore();
const gameStore = useGameStore();
const { t } = useI18n();

const activeTab = ref<"pet" | "interaction" | "window" | "todo">("pet");

const appearance = useAppearanceStore();
const { petDarkMode: isDarkMode } = storeToRefs(appearance);
const toggleTheme = appearance.togglePetTheme;

type TabItem = {
  key: "pet" | "interaction" | "window" | "todo";
  label: string;
  icon: any;
  en: string;
};

const tabs = computed(() => [
  { key: "pet", label: t("pet.tabs.pet"), icon: Ruler, en: "PET CONFIG" } as TabItem,
  {
    key: "interaction",
    label: t("pet.tabs.interaction"),
    icon: Book,
    en: "HISTORY DIALOGUE",
  } as TabItem,
  {
    key: "todo",
    label: t("pet.tabs.todo"),
    icon: CheckCircle2,
    en: "TODO LIST",
  } as TabItem,
  {
    key: "window",
    label: t("pet.tabs.window"),
    icon: Cat,
    en: "PROACTIVE SYSTEM",
  } as TabItem,
]);

const petScale = computed(() => settingsStore.pet.scale);
const petVolume = computed(() => settingsStore.characterVolume);
const petLive2dFps = computed(() => settingsStore.pet.live2dFps ?? 30);
const petLive2dClickJelly = computed(() => settingsStore.pet.live2dClickJelly !== false);
const petAccentColor = computed(() => settingsStore.pet.accentColor ?? "");
// 「跟随主界面」的预览色：主界面留空时即 variables.css 的默认青蓝
const mainAccentColor = computed(
  () => settingsStore.display.accentColor?.toLowerCase() || DEFAULT_ACCENT,
);
const petPanelAlpha = computed(() => settingsStore.pet.panelAlpha ?? 0.84);

const emitScaleChanged = async (scale: number) => {
  await appWindow.emit(PET_SCALE_EVENT, { scale });
};

const updateScale = async (scale: number) => {
  settingsStore.pet.scale = scale;
  await emitScaleChanged(settingsStore.pet.scale);
};

const resetScale = async () => {
  await updateScale(PET_SCALE_DEFAULT);
};

const emitVolumeChanged = async (volume: number) => {
  await appWindow.emit(PET_VOLUME_EVENT, { volume });
};

const updateVolume = async (volume: number) => {
  const normalizedVolume = Math.min(100, Math.max(0, Math.round(volume)));
  settingsStore.updateAudio({ characterVolume: normalizedVolume });
  await emitVolumeChanged(normalizedVolume);
};

const resetVolume = async () => {
  await updateVolume(DEFAULT_SETTINGS.audio.characterVolume);
};

const emitLive2dFpsChanged = async (fps: number) => {
  await appWindow.emit(PET_LIVE2D_FPS_EVENT, { fps });
};

const updateLive2dFps = async (fps: number) => {
  settingsStore.setPetLive2dFps(fps);
  await emitLive2dFpsChanged(fps);
};

const resetLive2dFps = async () => {
  await updateLive2dFps(DEFAULT_SETTINGS.pet.live2dFps);
};

const updateLive2dClickJelly = async (enabled: boolean) => {
  settingsStore.setPetLive2dClickJelly(enabled);
  await appWindow.emit(PET_JELLY_EVENT, { enabled });
};

// 空串 = 跟随主界面；本窗口的 --accent-color 由 useAccentColor 直接跟随 store 更新
const updateAccentColor = async (color: string) => {
  settingsStore.setPetAccentColor(color.toLowerCase());
  await appWindow.emit(PET_ACCENT_EVENT, { color: color.toLowerCase() });
};

// 本窗口的玻璃底由根节点上的 --pet-panel-alpha 驱动，桌宠窗靠事件同步
const updatePanelAlpha = async (alpha: number) => {
  const normalized = Math.min(1, Math.max(0.25, alpha));
  settingsStore.setPetPanelAlpha(normalized);
  await appWindow.emit(PET_PANEL_ALPHA_EVENT, { alpha: normalized });
};

const resetPanelAlpha = async () => {
  await updatePanelAlpha(DEFAULT_SETTINGS.pet.panelAlpha);
};

const closeWindow = async () => {
  await appWindow.close();
};

onMounted(async () => {
  // 先注册监听，再请求数据（避免响应在监听就绪前到达而被丢弃）
  const unlisten = await appWindow.listen<{ dialogHistory: any[] }>(
    DIALOG_HISTORY_EVENT,
    (event) => {
      const { dialogHistory } = event.payload;
      if (dialogHistory) {
        gameStore.dialogHistory = dialogHistory;
      }
    },
  );

  // 向主窗口请求当前历史数据（主窗口会响应 dialog-history-changed）
  await appWindow.emit("request-dialog-history");

  // 组件卸载时取消监听
  onUnmounted(() => {
    unlisten();
  });
});
</script>

<style scoped>
/* 设置窗出现过渡：轻微上浮 + 缩放淡入，窗口本体由后端即时显示 */
.pet-settings {
  animation: pet-settings-in 200ms cubic-bezier(0.2, 0.8, 0.2, 1);
}

@keyframes pet-settings-in {
  from {
    opacity: 0;
    transform: translateY(8px) scale(0.96);
  }
  to {
    opacity: 1;
    transform: none;
  }
}

/* 浅蓝毛玻璃表面：半透明渐变让底层桌面透出来，深色模式换深蓝玻璃。
   三档系数按缺省浓度 0.84 折算成原观感，背景透明度调低时整窗同比变透 */
.pet-settings-surface {
  --surface-alpha: var(--pet-panel-alpha, 0.84);
  background: linear-gradient(
    165deg,
    rgb(240 249 255 / calc(var(--surface-alpha) * 1.02)) 0%,
    rgb(224 242 254 / calc(var(--surface-alpha) * 0.86)) 55%,
    rgb(219 234 254 / calc(var(--surface-alpha) * 0.93)) 100%
  );
  box-shadow:
    0 18px 50px rgba(2, 62, 138, 0.22),
    inset 0 1px 0 rgba(255, 255, 255, 0.65);
}
.pet-settings-dark .pet-settings-surface {
  border-color: rgba(56, 132, 255, 0.22);
  background: linear-gradient(
    165deg,
    rgb(15 23 42 / calc(var(--surface-alpha) * 1.05)) 0%,
    rgb(12 25 48 / calc(var(--surface-alpha) * 0.95)) 55%,
    rgb(15 23 42 / calc(var(--surface-alpha) * 1.02)) 100%
  );
  box-shadow:
    0 18px 50px rgba(0, 0, 0, 0.45),
    inset 0 1px 0 rgba(148, 197, 255, 0.12);
}

/* 深色模式下玻璃变量的覆写要压过 glass-stage 基础定义 */
.pet-settings.pet-settings-dark {
  color-scheme: dark;
  --ink: #e8f2ff;
  --muted: #9db4d0;
  --rule: rgba(148, 197, 255, 0.18);
  --slip: rgba(148, 197, 255, 0.1);
  --thumb: rgba(148, 197, 255, 0.35);
  --button-hover: rgba(148, 197, 255, 0.16);
}

/* 内容区细滚动条 */
.pet-settings-body {
  scrollbar-width: thin;
  scrollbar-color: var(--thumb) transparent;
}
.pet-settings-body::-webkit-scrollbar {
  width: 6px;
}
.pet-settings-body::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: var(--thumb);
}
.pet-settings-body::-webkit-scrollbar-track {
  background: transparent;
}

/* 页面切换动画 */
.fade-slide-enter-active,
.fade-slide-leave-active {
  transition:
    opacity 0.25s ease,
    transform 0.25s cubic-bezier(0.2, 0.8, 0.2, 1);
}

.fade-slide-enter-from {
  opacity: 0;
  transform: translateY(10px);
}

.fade-slide-leave-to {
  opacity: 0;
  transform: translateY(-10px);
}
</style>
