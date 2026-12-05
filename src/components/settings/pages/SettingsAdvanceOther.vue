<template>
  <div class="flex h-full min-h-0 flex-col md:grid md:grid-cols-[min(30%,280px)_1fr]">
    <!-- 导航菜单：宽屏始终可见；窄屏仅在浏览菜单层级时可见 -->
    <nav
      ref="navContainerRef"
      v-show="!uiStore.isNarrowScreen || narrowViewLevel === 'menu'"
      @click="() => removeMoreMenu()"
      class="border-brand md:moreMenu:left-0 relative flex flex-col justify-start gap-6.25 overflow-y-auto border-b transition-all duration-300 ease-[cubic-bezier(0.18,0.89,0.32,1.00)] md:border-r md:border-b-0"
      :class="['md:left-0', 'translate-y-0', 'moreMenu:translate-y-0']"
    >
      <!-- 滑动指示器 -->
      <div
        ref="indicatorRef"
        class="bg-brand absolute left-2 z-0 w-[calc(100%-40px)] rounded-lg transition-all duration-300 ease-[cubic-bezier(0.18,0.89,0.32,1.00)]"
      ></div>

      <!-- 界面与外观：纯界面偏好，硬编码、即时生效，不走后端配置树 -->
      <div class="flex w-full flex-col gap-1">
        <span
          class="text-brand mb-1 block rounded-lg border border-white/10 bg-white/10 px-3.75 py-2.5 text-base font-bold shadow-[0_8px_32px_rgba(0,0,0,0.1),inset_0_1px_1px_rgba(255,255,255,0.1)]"
          >{{ $t("settings.advanceOther.uiAppearance.title") }}</span
        >
        <a
          v-for="subName in Object.keys(UI_APPEARANCE)"
          :key="subName"
          href="#"
          class="adv-nav-link relative z-10 block rounded-lg px-5 py-3 text-white no-underline transition-colors duration-200 hover:bg-gray-200 hover:text-black active:font-bold active:text-white"
          :class="{
            active: isActive(UI_APPEARANCE_CATEGORY, subName),
          }"
          @click.prevent="selectSubcategory(UI_APPEARANCE_CATEGORY, subName)"
        >
          {{ uiSubLabel(subName) }}
        </a>
      </div>

      <div
        v-for="(categoryData, categoryName) in configData"
        :key="categoryName"
        class="flex w-full flex-col gap-1"
      >
        <span
          class="text-brand mb-1 block rounded-lg border border-white/10 bg-white/10 px-3.75 py-2.5 text-base font-bold shadow-[0_8px_32px_rgba(0,0,0,0.1),inset_0_1px_1px_rgba(255,255,255,0.1)]"
          >{{ catLabel(categoryName) }}</span
        >
        <a
          v-for="(, subcategoryName) in categoryData.subcategories"
          :key="subcategoryName"
          href="#"
          class="adv-nav-link relative z-10 block rounded-lg px-5 py-3 text-white no-underline transition-colors duration-200 hover:bg-gray-200 hover:text-black active:font-bold active:text-white"
          :class="{
            active: isActive(categoryName, subcategoryName.toString()),
          }"
          @click.prevent="selectSubcategory(categoryName, subcategoryName.toString())"
        >
          {{ subLabel(subcategoryName) }}
        </a>
      </div>
    </nav>

    <!-- 设置内容区域：宽屏始终可见；窄屏仅在浏览内容层级时可见 -->
    <main
      v-show="!uiStore.isNarrowScreen || narrowViewLevel === 'content'"
      class="relative flex h-full justify-center overflow-auto px-10 py-10 md:px-10 md:py-0"
      :class="['translate-y-0', 'moreMenu:translate-y-0']"
    >
      <!-- 窄屏返回按钮 -->
      <button
        v-if="uiStore.isNarrowScreen"
        class="absolute top-0 left-4 flex items-center gap-1.5 rounded-lg px-2 py-1 text-sm text-white/70 transition-colors hover:bg-white/10 hover:text-white"
        @click="narrowViewLevel = 'menu'"
      >
        <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path
            stroke-linecap="round"
            stroke-linejoin="round"
            stroke-width="2"
            d="M15 19l-7-7 7-7"
          />
        </svg>
        {{ $t("settings.advanceOther.backToList") }}
      </button>
      <!-- 界面与外观：即时生效的前端偏好 -->
      <div v-if="activeSelection.category === UI_APPEARANCE_CATEGORY" class="active w-full">
        <div class="overflow-auto pt-2.5">
          <header class="border-brand mb-6 border-b pb-4">
            <h2 class="text-brand m-0 text-2xl font-semibold">
              {{ uiSubLabel(activeSelection.subcategory ?? "") }}
            </h2>
            <p class="mt-2 text-base">{{ uiSubDesc(activeSelection.subcategory ?? "") }}</p>
          </header>
          <div
            v-for="setting in uiAppearanceSettings"
            :key="setting.key"
            :data-setting-key="setting.key"
            class="mb-6 rounded-xl transition-shadow"
          >
            <SettingItem
              :setting="setting"
              :options="setting.options"
              @update:value="(value) => setting.write(value)"
            />
          </div>
        </div>
      </div>
      <div v-else-if="selectedSubcategory" class="active w-full">
        <div class="overflow-auto pt-2.5">
          <header class="border-brand mb-6 border-b pb-4">
            <h2 class="text-brand m-0 text-2xl font-semibold">
              {{ subLabel(activeSelection.subcategory ?? "") }}
            </h2>
            <p class="mt-2 text-base">
              {{
                subDesc(activeSelection.subcategory ?? "", selectedSubcategory.description) ||
                $t("settings.advanceOther.subcategoryDesc", {
                  name: subLabel(activeSelection.subcategory ?? ""),
                })
              }}
            </p>
          </header>

          <form @submit.prevent="saveSettings">
            <div
              v-for="setting in selectedSubcategory.settings"
              :key="setting.key"
              :data-setting-key="setting.key"
              class="mb-6 rounded-xl transition-shadow"
            >
              <SettingItem
                :setting="localizedSetting(setting)"
                @update:value="(value) => (setting.value = value)"
              />
            </div>
          </form>
          <section
            v-if="activeSelection.category === 'TTS 配置'"
            data-setting-anchor="tts-control"
            class="mb-6 rounded-xl border border-white/10 bg-black/15 p-4"
          >
            <h3 class="mb-1 text-base font-semibold text-white">
              {{ $t("settings.advanceOther.ttsControl.title") }}
            </h3>
            <p class="mb-3 text-sm leading-6 text-white/65">
              {{ $t("settings.advanceOther.ttsControl.desc") }}
            </p>
            <Button type="big" :disabled="isReconnectingTts" @click="forceReconnectTts">
              <RefreshCw :size="18" :class="{ 'animate-spin': isReconnectingTts }" />
              {{
                isReconnectingTts
                  ? $t("settings.advanceOther.ttsControl.reconnecting")
                  : $t("settings.advanceOther.ttsControl.forceReconnect")
              }}
            </Button>
            <p
              v-if="reconnectStatus.message"
              class="mt-2 text-sm"
              :class="reconnectStatus.colorClass"
            >
              {{ reconnectStatus.message }}
            </p>
          </section>

          <!-- 保存操作区域 -->
          <div
            class="bg-brand inline-flex min-w-30 cursor-pointer flex-col gap-2 rounded-lg border-none px-5 py-2.5 text-sm font-medium text-white transition-colors duration-200 hover:bg-[#0056b3]"
            @click="saveSettings"
          >
            <button
              class="m-0 h-full w-full cursor-pointer border-none bg-transparent p-0 text-white"
            >
              {{ $t("settings.advanceOther.saveButton") }}
            </button>
            <p
              :class="saveStatus.colorClass"
              class="max-w-75 text-xs wrap-break-word whitespace-normal"
            >
              {{ saveStatus.message }}
            </p>
          </div>
        </div>
      </div>
      <div v-else-if="!isLoading && !Object.keys(configData).length" class="active w-full">
        <div class="advanced-settings-container">
          <header>
            <h2 class="adv-title">{{ $t("settings.advanceOther.loadFailed") }}</h2>
            <p class="adv-description">{{ $t("settings.advanceOther.loadFailedDesc") }}</p>
          </header>
        </div>
      </div>
    </main>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, onUnmounted, computed, reactive, watch, nextTick } from "vue";
import { useI18n } from "vue-i18n";
import { useUIStore } from "@/stores/modules/ui/ui";
import {
  useSettingsStore,
  type SettingsNavPosition,
  type CursorEffectEngine,
} from "@/stores/modules/settings";
import SettingItem from "@/components/base/items/SettingItem.vue";
import { Button } from "@/components/base";
import { getEnvConfigSettings, saveEnvConfigSettings } from "@/api/services/config";
import { reactivateTTS } from "@/api/services/game-info";
import { switchLlm } from "@/api/services/llm-providers";
import { RefreshCw } from "@lucide/vue";
import { useJumpRevealer } from "@/components/settings/search/advanceJump";

// --- 响应式状态定义 ---
const uiStore = useUIStore();
const settingsStore = useSettingsStore();
const { t, te } = useI18n();

// 后端配置树的分类/子类/设置项描述均为中文（config/tree.rs），
// 这里按名称/键查 i18n 词条做界面日文化；查不到时回退后端原文。
const catLabel = (name: string) =>
  te(`settings.advanceOther.categories.${name}`)
    ? t(`settings.advanceOther.categories.${name}`)
    : name;
const subLabel = (name: string) =>
  te(`settings.advanceOther.subcategories.${name}`)
    ? t(`settings.advanceOther.subcategories.${name}`)
    : name;
const subDesc = (name: string, fallback: string) =>
  te(`settings.advanceOther.subcategoryDescs.${name}`)
    ? t(`settings.advanceOther.subcategoryDescs.${name}`)
    : fallback;
const localizedSetting = (setting: any) => ({
  ...setting,
  description: te(`settings.advanceOther.fields.${setting.key}`)
    ? t(`settings.advanceOther.fields.${setting.key}`)
    : setting.description,
});
const narrowViewLevel = ref<"menu" | "content">("menu");
const isLoading = ref(false);
const configData = ref<Record<string, any>>({});
const activeSelection = reactive({
  category: null as string | null,
  subcategory: null as string | null,
});

// 「界面与外观」：纯界面偏好，硬编码、即时生效写 settingsStore，不进后端配置树
const UI_APPEARANCE_CATEGORY = "uiAppearance";

interface UiSettingDef {
  key: string;
  type: "bool" | "options" | "number";
  options?: { labelKey: string; value: string }[];
  read: () => string | boolean | number;
  write: (value: string) => void;
}
const clampFps = (n: number) =>
  Number.isFinite(n) ? Math.max(10, Math.min(300, Math.round(n))) : 30;
const UI_APPEARANCE: Record<
  string,
  { labelKey: string; descKey: string; settings: UiSettingDef[] }
> = {
  interface: {
    labelKey: "settings.advanceOther.uiAppearance.interfaceLabel",
    descKey: "settings.advanceOther.uiAppearance.interfaceDesc",
    settings: [
      {
        key: "settingsNavPosition",
        type: "options",
        options: [
          { labelKey: "settings.advanceOther.uiAppearance.navAuto", value: "auto" },
          { labelKey: "settings.advanceOther.uiAppearance.navTop", value: "top" },
          { labelKey: "settings.advanceOther.uiAppearance.navBottom", value: "bottom" },
        ],
        read: () => settingsStore.display.settingsNavPosition,
        write: (v) => settingsStore.setSettingsNavPosition(v as SettingsNavPosition),
      },
      {
        key: "vueDevToolsEnabled",
        type: "bool",
        read: () => settingsStore.text.vueDevToolsEnabled,
        write: (v) => settingsStore.update("text.vueDevToolsEnabled", v === "true"),
      },
    ],
  },
  animation: {
    labelKey: "settings.advanceOther.uiAppearance.animationLabel",
    descKey: "settings.advanceOther.uiAppearance.animationDesc",
    settings: [
      {
        key: "globalMouseTrailEnabled",
        type: "bool",
        read: () => settingsStore.globalMouseTrailEnabled,
        write: (v) => settingsStore.setGlobalMouseTrailEnabled(v === "true"),
      },
      {
        key: "clickAnimationEnabled",
        type: "bool",
        read: () => settingsStore.clickAnimationEnabled,
        write: (v) => settingsStore.setClickAnimationEnabled(v === "true"),
      },
      {
        key: "cursorEffectEngine",
        type: "options",
        options: [
          { labelKey: "settings.advanceOther.uiAppearance.clickEffectBa", value: "ba-click-fx" },
          { labelKey: "settings.advanceOther.uiAppearance.clickEffectLegacy", value: "legacy" },
        ],
        read: () => settingsStore.cursorEffectEngine,
        write: (v) => settingsStore.setCursorEffectEngine(v as CursorEffectEngine),
      },
      {
        key: "mainMenuStarsEnabled",
        type: "bool",
        read: () => settingsStore.mainMenuStarsEnabled,
        write: (v) => settingsStore.setMainMenuStarsEnabled(v === "true"),
      },
      {
        key: "mainMenuMeteorsEnabled",
        type: "bool",
        read: () => settingsStore.mainMenuMeteorsEnabled,
        write: (v) => settingsStore.setMainMenuMeteorsEnabled(v === "true"),
      },
      {
        key: "meteorFps",
        type: "number",
        read: () => settingsStore.meteorFps,
        write: (v) => settingsStore.setMeteorFps(clampFps(Number(v))),
      },
      {
        key: "starsFps",
        type: "number",
        read: () => settingsStore.starsFps,
        write: (v) => settingsStore.setStarsFps(clampFps(Number(v))),
      },
      {
        key: "affectionHeartbeatEnabled",
        type: "bool",
        read: () => settingsStore.affectionHeartbeatEnabled,
        write: (v) => settingsStore.setAffectionHeartbeatEnabled(v === "true"),
      },
      {
        key: "affectionWaveEnabled",
        type: "bool",
        read: () => settingsStore.affectionWaveEnabled,
        write: (v) => settingsStore.setAffectionWaveEnabled(v === "true"),
      },
    ],
  },
};

const uiSubLabel = (name: string) => t(UI_APPEARANCE[name]?.labelKey ?? name);
const uiSubDesc = (name: string) => t(UI_APPEARANCE[name]?.descKey ?? "");

interface RenderedUiSetting {
  key: string;
  value: string;
  type: "bool" | "text" | "number";
  description: string;
  options?: { label: string; value: string }[];
  write: (value: string) => void;
}
const uiAppearanceSettings = computed<RenderedUiSetting[]>(() => {
  if (activeSelection.category !== UI_APPEARANCE_CATEGORY) return [];
  const sub = UI_APPEARANCE[activeSelection.subcategory ?? ""];
  if (!sub) return [];
  return sub.settings.map((s) => ({
    key: s.key,
    value: String(s.read()),
    type: s.type === "options" ? "text" : s.type,
    description: t(`settings.advanceOther.uiAppearance.fields.${s.key}`),
    options: s.options?.map((o) => ({ label: t(o.labelKey), value: o.value })),
    write: s.write,
  }));
});

const saveStatus = reactive({
  message: "",
  colorClass: "text-green-500",
});
const isReconnectingTts = ref(false);
const reconnectStatus = reactive({
  message: "",
  colorClass: "text-green-400",
});
let reconnectStatusTimer: ReturnType<typeof setTimeout> | null = null;

const emit = defineEmits<{
  "remove-more-menu-from-b": [];
}>();

// --- Refs for DOM elements ---
const navContainerRef = ref<HTMLElement | null>(null);
const indicatorRef = ref<HTMLElement | null>(null);

// --- 计算属性 ---
const selectedSubcategory = computed(() => {
  if (activeSelection.category && activeSelection.subcategory) {
    return configData.value[activeSelection.category]?.subcategories[activeSelection.subcategory];
  }
  return null;
});

// --- 方法定义 ---

const isActive = (category: string, subcategory: string) => {
  return activeSelection.category === category && activeSelection.subcategory === subcategory;
};

const selectSubcategory = (category: string, subcategory: string) => {
  activeSelection.category = category;
  activeSelection.subcategory = subcategory;
  // 窄屏下自动切换到内容视图
  if (uiStore.isNarrowScreen) {
    narrowViewLevel.value = "content";
  }
};

const saveSettings = async () => {
  if (!selectedSubcategory.value) return;

  const formData: Record<string, string> = {};
  selectedSubcategory.value.settings.forEach((setting: { key: string; value: string }) => {
    formData[setting.key] = setting.value;
  });

  isLoading.value = true;
  saveStatus.message = "";

  try {
    saveStatus.message = (await saveEnvConfigSettings(formData)).message;
    if (Object.prototype.hasOwnProperty.call(formData, "llm.timeout_secs")) {
      await switchLlm();
    }
    saveStatus.colorClass = "text-green-500";

    await loadConfig(false);
  } catch (error: any) {
    // 后端命令的错误是字符串，直接取 error.message 会渲染成 "错误: undefined"
    saveStatus.message = t("settings.advanceOther.msg.error", {
      error: typeof error === "string" ? error : error.message,
    });
    saveStatus.colorClass = "text-red-500";
  } finally {
    isLoading.value = false;
    setTimeout(() => {
      saveStatus.message = "";
    }, 5000);
  }
};

const forceReconnectTts = async () => {
  if (isReconnectingTts.value) return;

  isReconnectingTts.value = true;
  reconnectStatus.message = t("settings.advanceOther.msg.ttsReactivating");
  reconnectStatus.colorClass = "text-white/70";
  if (reconnectStatusTimer) {
    clearTimeout(reconnectStatusTimer);
    reconnectStatusTimer = null;
  }

  try {
    await reactivateTTS();
    reconnectStatus.message = t("settings.advanceOther.msg.ttsReactivated");
    reconnectStatus.colorClass = "text-green-400";
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    reconnectStatus.message = t("settings.advanceOther.msg.ttsReconnectFailed", {
      error: message,
    });
    reconnectStatus.colorClass = "text-red-400";
  } finally {
    isReconnectingTts.value = false;
    reconnectStatusTimer = setTimeout(() => {
      reconnectStatus.message = "";
      reconnectStatusTimer = null;
    }, 8000);
  }
};

let configLoadPromise: Promise<void> | null = null;
let pendingJumpReveals = 0;

const runLoadConfig = async (selectFirst = true) => {
  isLoading.value = true;
  try {
    configData.value = await getEnvConfigSettings();

    if (
      selectFirst &&
      pendingJumpReveals === 0 &&
      !activeSelection.category &&
      Object.keys(configData.value).length > 0
    ) {
      const firstCategory = Object.keys(configData.value)[0];
      if (firstCategory) {
        const firstSubcategory = Object.keys(
          configData.value[firstCategory]?.subcategories || {},
        )[0];

        if (firstCategory && firstSubcategory) {
          selectSubcategory(firstCategory, firstSubcategory);
        }
      }
    }
  } catch (error: any) {
    console.error(error);
    saveStatus.message = t("settings.advanceOther.msg.loadConfigFailed", {
      error: error.message,
    });
    saveStatus.colorClass = "text-red-500";
  } finally {
    isLoading.value = false;
  }
};

const loadConfig = (selectFirst = true): Promise<void> => {
  const task = runLoadConfig(selectFirst);
  configLoadPromise = task;
  return task.finally(() => {
    if (configLoadPromise === task) configLoadPromise = null;
  });
};

// --- 导航指示器逻辑 ---
const updateIndicatorPosition = () => {
  if (!navContainerRef.value || !indicatorRef.value) return;

  const activeLink = navContainerRef.value.querySelector(".adv-nav-link.active") as HTMLElement;

  if (activeLink) {
    const top = activeLink.offsetTop;
    const height = activeLink.offsetHeight;

    if (top) {
      indicatorRef.value.style.top = `${top}px`;
    }
    if (height) {
      indicatorRef.value.style.height = `${height}px`;
    }
  }
};

// --- 监听导航容器尺寸变化 ---
const setupNavResizeObserver = () => {
  if (!navContainerRef.value) return;

  const resizeObserver = new ResizeObserver(() => {
    updateIndicatorPosition();
  });

  resizeObserver.observe(navContainerRef.value);
};

// 监视 activeSelection 的变化，并在 DOM 更新后移动指示器
watch(
  activeSelection,
  async () => {
    await nextTick();
    updateIndicatorPosition();
  },
  { deep: true },
);

useJumpRevealer("other", async (target) => {
  pendingJumpReveals += 1;
  try {
    if (target.category === UI_APPEARANCE_CATEGORY) {
      const subKeys = Object.keys(UI_APPEARANCE);
      const targetSub =
        target.subcategory && UI_APPEARANCE[target.subcategory] ? target.subcategory : subKeys[0];
      if (targetSub) {
        selectSubcategory(UI_APPEARANCE_CATEGORY, targetSub);
      }
      await nextTick();
      updateIndicatorPosition();
      navContainerRef.value
        ?.querySelector<HTMLElement>(".adv-nav-link.active")
        ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
      return;
    }

    if (configLoadPromise) {
      await configLoadPromise;
    } else if (Object.keys(configData.value).length === 0) {
      await loadConfig(false);
    }

    if (Object.keys(configData.value).length === 0) return;

    const targetCat = target.category;
    let targetSub = target.subcategory;

    if (targetCat && (!targetSub || !configData.value[targetCat]?.subcategories?.[targetSub])) {
      targetSub = Object.keys(configData.value[targetCat]?.subcategories ?? {})[0];
    }

    if (targetCat && targetSub && configData.value[targetCat]?.subcategories?.[targetSub]) {
      selectSubcategory(targetCat, targetSub);
    } else if (!activeSelection.category) {
      const firstCat = Object.keys(configData.value)[0];
      const firstSub = firstCat
        ? Object.keys(configData.value[firstCat]?.subcategories ?? {})[0]
        : undefined;
      if (firstCat && firstSub) {
        selectSubcategory(firstCat, firstSub);
      }
    }

    await nextTick();
    updateIndicatorPosition();
    navContainerRef.value
      ?.querySelector<HTMLElement>(".adv-nav-link.active")
      ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  } finally {
    pendingJumpReveals -= 1;
  }
});

// --- 生命周期钩子 ---
onMounted(async () => {
  await (configLoadPromise ?? loadConfig());
  await nextTick();
  updateIndicatorPosition();
  setupNavResizeObserver();
});

onUnmounted(() => {
  if (reconnectStatusTimer) {
    clearTimeout(reconnectStatusTimer);
  }
});

// --- 窄屏菜单控制 ---
const addMoreMenu = () => {
  const btnEl = navContainerRef.value as HTMLElement | null;
  if (btnEl) {
    btnEl.classList.add("moreMenu");
  }
};

const removeMoreMenu = () => {
  const btnEl = navContainerRef.value as HTMLElement | null;
  if (btnEl) {
    btnEl.classList.remove("moreMenu");
  }
  emit("remove-more-menu-from-b");
};

defineExpose({
  addMoreMenu,
});
</script>
