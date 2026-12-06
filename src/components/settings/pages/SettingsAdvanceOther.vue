<template>
  <div class="space-y-7">
    <!-- 界面与外观：即时生效的前端偏好 -->
    <div v-if="category === UI_APPEARANCE_CATEGORY" class="stage-list">
      <ConfigRow
        v-for="setting in uiSettings"
        :key="setting.key"
        :setting="setting"
        :options="setting.options"
        @update="setting.write"
      />
    </div>

    <template v-else-if="sub">
      <div class="stage-list">
        <ConfigRow
          v-for="setting in sub.settings"
          :key="setting.key"
          :setting="setting"
          @update="(v) => (setting.value = v)"
        />
      </div>

      <GlassSection
        v-if="category === 'TTS 配置'"
        :title="$t('settings.advanceOther.ttsControl.title')"
      >
        <GlassRow
          :title="$t('settings.advanceOther.ttsControl.forceReconnect')"
          :desc="reconnect.message || $t('settings.advanceOther.ttsControl.desc')"
        >
          <button
            type="button"
            class="stage-btn"
            :disabled="reconnecting"
            @click="forceReconnectTts"
          >
            <RefreshCw :size="15" :class="{ 'animate-spin': reconnecting }" />
            {{
              reconnecting
                ? $t("settings.advanceOther.ttsControl.reconnecting")
                : $t("settings.advanceOther.ttsControl.forceReconnect")
            }}
          </button>
        </GlassRow>
      </GlassSection>
    </template>

    <div v-else-if="configError" class="py-16 text-center">
      <p class="text-sm font-medium">{{ $t("settings.advanceOther.loadFailed") }}</p>
      <p class="mt-1 text-xs text-(--muted)">{{ $t("settings.advanceOther.loadFailedDesc") }}</p>
    </div>
  </div>
</template>

<script lang="ts">
/** 界面与外观的二级目录，供高级设置左侧目录列出 */
export const UI_APPEARANCE_CATEGORY = "uiAppearance";
export const UI_APPEARANCE_SUBS = ["interface", "animation"] as const;
</script>

<script setup lang="ts">
import { computed, onUnmounted, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import { RefreshCw } from "@lucide/vue";
import GlassRow from "@/components/ui/GlassRow.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import ConfigRow from "../advance/ConfigRow.vue";
import { configError, findSubcategory } from "../advance/configTree";
import {
  useSettingsStore,
  type CursorEffectEngine,
  type SettingsNavPosition,
} from "@/stores/modules/settings";
import { reactivateTTS } from "@/api/services/game-info";

/** 全部设置的正文：按目录选中的分类与子类显示对应设置项，保存由外层标题栏负责 */
const props = defineProps<{ category: string; subcategory: string }>();

const settingsStore = useSettingsStore();
const { t } = useI18n();

const sub = computed(() => findSubcategory(props.category, props.subcategory));

// 界面与外观：纯前端偏好，即时写入 settingsStore，不进后端配置树
interface UiSettingDef {
  key: string;
  type: "bool" | "options" | "number";
  options?: { labelKey: string; value: string }[];
  read: () => string | boolean | number;
  write: (value: string) => void;
}
const clampFps = (n: number) =>
  Number.isFinite(n) ? Math.max(10, Math.min(300, Math.round(n))) : 30;
const UI_APPEARANCE: Record<(typeof UI_APPEARANCE_SUBS)[number], UiSettingDef[]> = {
  interface: [
    {
      key: "settingsNavPosition",
      type: "options",
      options: [
        { labelKey: "settings.advanceOther.uiAppearance.navAuto", value: "auto" },
        { labelKey: "settings.advanceOther.uiAppearance.navTop", value: "top" },
        { labelKey: "settings.advanceOther.uiAppearance.navLeft", value: "left" },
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
  animation: [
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
};

const uiSettings = computed(() =>
  (UI_APPEARANCE[props.subcategory as (typeof UI_APPEARANCE_SUBS)[number]] ?? []).map((s) => ({
    key: s.key,
    value: String(s.read()),
    type: s.type === "options" ? "text" : s.type,
    description: t(`settings.advanceOther.uiAppearance.fields.${s.key}`),
    options: s.options?.map((o) => ({ label: t(o.labelKey), value: o.value })),
    write: s.write,
  })),
);

// TTS 服务重启后解除离线状态
const reconnecting = ref(false);
const reconnect = reactive({ message: "" });
let reconnectTimer: ReturnType<typeof setTimeout> | null = null;

async function forceReconnectTts() {
  if (reconnecting.value) return;
  reconnecting.value = true;
  reconnect.message = t("settings.advanceOther.msg.ttsReactivating");
  if (reconnectTimer) clearTimeout(reconnectTimer);
  try {
    await reactivateTTS();
    reconnect.message = t("settings.advanceOther.msg.ttsReactivated");
  } catch (error) {
    reconnect.message = t("settings.advanceOther.msg.ttsReconnectFailed", {
      error: error instanceof Error ? error.message : String(error),
    });
  } finally {
    reconnecting.value = false;
    reconnectTimer = setTimeout(() => (reconnect.message = ""), 8000);
  }
}

onUnmounted(() => {
  if (reconnectTimer) clearTimeout(reconnectTimer);
});
</script>
