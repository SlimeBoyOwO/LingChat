<template>
  <div class="space-y-6">
    <!-- 访问权限 -->
    <GlassSection
      :title="t('ui.toolCalls.accessModeTitle')"
      :desc="t('ui.toolCalls.accessModeHint')"
    >
      <button
        v-for="mode in accessModes"
        :key="mode"
        type="button"
        class="flex w-full items-start gap-3 px-4 py-3.5 text-left transition-colors first:rounded-t-xl last:rounded-b-xl hover:bg-white/5 md:px-5"
        :aria-pressed="settings.access_mode === mode"
        @click="selectAccessMode(mode)"
      >
        <span
          class="mt-0.5 grid size-4 shrink-0 place-items-center rounded-full border transition-colors"
          :class="
            settings.access_mode === mode
              ? mode === 'full_access'
                ? 'border-(--earned)'
                : 'border-(--stage-accent)'
              : 'border-(--thumb)'
          "
        >
          <span
            v-if="settings.access_mode === mode"
            class="size-2 rounded-full"
            :class="mode === 'full_access' ? 'bg-(--earned)' : 'bg-(--stage-accent)'"
          />
        </span>
        <span class="min-w-0 flex-1">
          <span
            class="flex flex-wrap items-center gap-2 text-sm font-medium"
            :class="mode === 'full_access' ? 'text-(--earned)' : 'text-(--ink)'"
          >
            {{ t(`ui.toolCalls.accessModes.${mode}.label`) }}
            <span
              v-if="settings.access_mode === mode"
              class="rounded-full border px-2 py-px text-[11px] font-normal"
              :class="
                mode === 'full_access'
                  ? 'border-(--earned)/60'
                  : 'border-(--stage-accent)/60 text-(--stage-accent)'
              "
            >
              {{ t("ui.toolCalls.accessModeSelected") }}
            </span>
          </span>
          <span class="mt-1 block text-xs leading-relaxed text-(--muted)">
            {{ t(`ui.toolCalls.accessModes.${mode}.description`) }}
          </span>
        </span>
      </button>

      <p
        v-if="settings.access_mode === 'full_access'"
        class="px-4 py-3 text-xs leading-relaxed text-(--earned) md:px-5"
      >
        {{ t("ui.toolCalls.fullAccessSettingsWarning") }}
      </p>

      <!-- 完全访问下的管理员运行状态（仅 Windows） -->
      <div
        v-if="settings.access_mode === 'full_access' && windows"
        class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-3.5 md:px-5"
      >
        <div class="min-w-0 flex-1 basis-60">
          <p class="flex items-center gap-2 text-sm font-medium">
            <span
              class="size-2 shrink-0 rounded-full"
              :class="elevationStatus === 'elevated' ? 'bg-(--improved)' : 'bg-(--earned)'"
            />
            {{ t("ui.toolCalls.adminModeTitle") }}
          </p>
          <p class="mt-1 text-xs leading-relaxed text-(--muted)">
            {{
              t(
                elevationStatus === "elevated"
                  ? "ui.toolCalls.adminModeElevated"
                  : elevationStatus === "checking"
                    ? "ui.toolCalls.adminModeChecking"
                    : "ui.toolCalls.adminModeStandard",
              )
            }}
          </p>
          <p
            v-if="elevationStatus !== 'elevated'"
            class="mt-1 text-xs leading-relaxed text-(--muted)/80"
          >
            {{ t("ui.toolCalls.adminModeHint") }}
          </p>
        </div>
        <button
          v-if="elevationStatus !== 'elevated'"
          type="button"
          class="stage-btn shrink-0 text-(--earned)"
          :disabled="elevationRestarting || elevationStatus === 'checking'"
          @click="restartAsAdmin"
        >
          <ShieldCheck :size="15" />
          {{
            t(
              elevationRestarting
                ? "ui.toolCalls.adminModeRestarting"
                : "ui.toolCalls.adminModeRestart",
            )
          }}
        </button>
      </div>
    </GlassSection>

    <!-- 调用与检索 -->
    <GlassSection>
      <GlassRow
        :title="t('ui.toolCalls.maxToolRoundsTitle')"
        :desc="t('ui.toolCalls.maxToolRoundsHint')"
      >
        <div class="flex flex-col items-start gap-1 sm:items-end">
          <div class="flex items-center gap-2">
            <input
              v-model.number="settings.max_tool_rounds"
              type="number"
              :min="MIN_TOOL_ROUND_LIMIT"
              :max="MAX_TOOL_ROUND_LIMIT"
              step="1"
              class="stage-field w-24 py-2 text-center"
              :aria-label="t('ui.toolCalls.maxToolRoundsTitle')"
            />
            <span class="text-sm text-(--muted)">{{ t("ui.toolCalls.maxToolRoundsUnit") }}</span>
          </div>
          <p class="text-xs text-(--muted)">
            {{
              t("ui.toolCalls.maxToolRoundsRange", {
                min: MIN_TOOL_ROUND_LIMIT,
                max: MAX_TOOL_ROUND_LIMIT,
                default: DEFAULT_TOOL_ROUND_LIMIT,
              })
            }}
          </p>
        </div>
      </GlassRow>

      <GlassRow :title="t('ui.toolCalls.toolRagTitle')" :desc="t('ui.toolCalls.toolRagHint')">
        <Toggle
          :checked="settings.tool_rag"
          @change="(value: boolean) => (settings.tool_rag = value)"
        />
      </GlassRow>

      <GlassRow
        v-if="settings.tool_rag"
        :title="t('ui.toolCalls.toolCacheCapacityTitle')"
        :desc="
          t('ui.toolCalls.toolCacheCapacityHint', {
            min: MIN_TOOL_CACHE_CAPACITY,
            max: MAX_TOOL_CACHE_CAPACITY,
          })
        "
      >
        <div class="flex items-center gap-2">
          <input
            v-model.number="settings.tool_cache_capacity"
            type="number"
            :min="MIN_TOOL_CACHE_CAPACITY"
            :max="MAX_TOOL_CACHE_CAPACITY"
            step="1"
            class="stage-field w-20 py-2 text-center"
            :aria-label="t('ui.toolCalls.toolCacheCapacityTitle')"
          />
          <span class="text-sm text-(--muted)">{{ t("ui.toolCalls.toolCacheCapacityUnit") }}</span>
        </div>
      </GlassRow>

      <GlassRow
        :title="t('ui.toolCalls.toolRecommendTitle')"
        :desc="t('ui.toolCalls.toolRecommendHint')"
        stack
      >
        <div class="stage-segment">
          <button
            v-for="mode in toolRecommendModes"
            :key="mode"
            type="button"
            :aria-pressed="settings.tool_recommend_mode === mode"
            @click="settings.tool_recommend_mode = mode"
          >
            {{ t(`ui.toolCalls.toolRecommendModes.${mode}.label`) }}
          </button>
        </div>
        <p class="mt-2 text-xs leading-relaxed text-(--muted)">
          {{ t(`ui.toolCalls.toolRecommendModes.${settings.tool_recommend_mode}.description`) }}
        </p>
      </GlassRow>
    </GlassSection>

    <!-- 恢复默认 -->
    <GlassSection>
      <GlassRow :title="t('ui.toolCalls.resetAll')" :desc="t('ui.toolCalls.resetAllHint')">
        <button type="button" class="stage-btn text-(--earned)" @click="resetAll">
          <RotateCcw :size="14" />
          {{ t("ui.toolCalls.resetAll") }}
        </button>
      </GlassRow>
    </GlassSection>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { RotateCcw, ShieldCheck } from "@lucide/vue";
import {
  getToolElevationStatus,
  restartToolProcessAsAdmin,
  type ToolAccessMode,
  type ToolRecommendMode,
  type ToolSettings,
} from "@/api/services/tool-settings";
import { useToolSettingsStore } from "@/stores/modules/settings/tools";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useUIStore } from "@/stores/modules/ui/ui";
import { isWindows } from "@/utils/platform";
import Toggle from "@/components/base/widget/Toggle.vue";
import GlassRow from "@/components/ui/GlassRow.vue";
import GlassSection from "@/components/ui/GlassSection.vue";

const settings = defineModel<ToolSettings>({ required: true });
const { t } = useI18n();
const store = useToolSettingsStore();
const dialogStore = useDialogStore();

const accessModes: ToolAccessMode[] = ["manual", "auto_approve", "full_access"];
const toolRecommendModes: ToolRecommendMode[] = ["off", "agent", "rag"];
const DEFAULT_TOOL_ROUND_LIMIT = 8;
const MIN_TOOL_ROUND_LIMIT = 1;
const MAX_TOOL_ROUND_LIMIT = 64;
const MIN_TOOL_CACHE_CAPACITY = 1;
const MAX_TOOL_CACHE_CAPACITY = 20;

const windows = isWindows();
const elevationStatus = ref<"checking" | "standard" | "elevated">("checking");
const elevationRestarting = ref(false);

async function selectAccessMode(mode: ToolAccessMode) {
  if (mode === settings.value.access_mode) return;
  if (mode === "full_access") {
    const approved = await dialogStore.confirm(
      t("ui.toolCalls.fullAccessConfirmMessage"),
      t("ui.toolCalls.fullAccessConfirmTitle"),
    );
    if (!approved) return;
  }
  settings.value.access_mode = mode;
}

async function refreshElevationStatus() {
  elevationStatus.value = "checking";
  try {
    elevationStatus.value = (await getToolElevationStatus()) ? "elevated" : "standard";
  } catch (error) {
    console.warn("读取管理员权限状态失败:", error);
    elevationStatus.value = "standard";
  }
}

async function restartAsAdmin() {
  if (elevationRestarting.value) return;
  const approved = await dialogStore.confirm(
    t("ui.toolCalls.adminModeConfirmMessage"),
    t("ui.toolCalls.adminModeConfirmTitle"),
  );
  if (!approved) return;
  await store.saveDraft("general");
  elevationRestarting.value = true;
  try {
    await restartToolProcessAsAdmin();
  } catch (error) {
    elevationRestarting.value = false;
    const ui = useUIStore();
    ui.showNotification({
      type: "error",
      title: t("ui.toolCalls.adminModeRestart"),
      message: t("ui.toolCalls.adminModeRestartFailed", { message: String(error) }),
      skipTipsCheck: true,
    });
  }
}

async function resetAll() {
  const approved = await dialogStore.confirm(
    t("ui.toolCalls.resetConfirmMessage"),
    t("ui.toolCalls.resetConfirmTitle"),
  );
  if (!approved) return;
  store.disableAll();
  store.openDraft("general");
  Object.assign(settings.value, store.drafts.general);
}

onMounted(() => {
  if (windows) void refreshElevationStatus();
});
</script>
