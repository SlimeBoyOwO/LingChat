<template>
  <!-- 视图：主动对话设置，沿用高级设置「全部设置」的分组卡片样式 -->
  <div v-if="uiStore.scheduleView === 'proactive_settings'" class="space-y-7">
    <template v-for="group in groups" :key="group.key">
      <GlassSection :title="group.title" :desc="group.desc">
        <ConfigRow
          v-for="setting in group.sub.settings"
          :key="setting.key"
          :setting="setting"
          :options="optionsFor(setting)"
          @update="(value) => updateSetting(setting, value)"
        />
        <!-- 期望间隔是个抽象数字，这里回显它反推出来的兴趣增长范围 -->
        <p
          v-if="group.key === INTERVAL_SUB && growthRange"
          class="px-4 py-2.5 text-xs text-(--muted) md:px-5"
        >
          {{
            $t("ui.proactivePage.growthRangeHint", {
              min: growthRange[0].toFixed(2),
              max: growthRange[1].toFixed(2),
            })
          }}
        </p>
      </GlassSection>
    </template>

    <p v-if="saveStatus.message" class="text-sm" :style="{ color: saveStatus.color }">
      {{ saveStatus.message }}
    </p>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, onBeforeUnmount, reactive, computed, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useUIStore } from "@/stores/modules/ui/ui";
import { previewProactiveInterestRange, reloadProactiveSystem } from "@/api/services/schedule";
import type { ConfigSetting } from "@/components/settings/advance/configTree";
import {
  findSetting,
  findSubcategory,
  loadConfigTree,
  saveConfigSettings,
} from "@/components/settings/advance/configTree";
import ConfigRow from "@/components/settings/advance/ConfigRow.vue";
import GlassSection from "@/components/ui/GlassSection.vue";

const { t, te } = useI18n();
const uiStore = useUIStore();

const CATEGORY = "主动对话配置";
const INTERVAL_KEY = "PROACTIVE_EXPECTED_INTERVAL_MINUTES";
const INTERVAL_SUB = "基础开关";
const SUBCATEGORY_ORDER = [INTERVAL_SUB, "视觉感知设置", "感知与话题配置"];

const subLabel = (name: string) =>
  te(`settings.advanceOther.subcategories.${name}`)
    ? t(`settings.advanceOther.subcategories.${name}`)
    : name;
const subDesc = (name: string, fallback: string) => {
  const key = `settings.advanceOther.subcategoryDescs.${name}`;
  return te(key) ? t(key) : fallback;
};

/** 按固定顺序取后端配置树里主动对话的三个子类，数据与「全部设置」同源 */
const groups = computed(() =>
  SUBCATEGORY_ORDER.flatMap((key) => {
    const sub = findSubcategory(CATEGORY, key);
    return sub ? [{ key, sub, title: subLabel(key), desc: subDesc(key, sub.description) }] : [];
  }),
);

const reminderStyleOptions = computed(() => [
  { value: "role", label: t("ui.proactivePage.todoReminderStyleRole") },
  { value: "toast", label: t("ui.proactivePage.todoReminderStyleToast") },
]);

// 二选一设置项：把选项按钮组的 options 传给 ConfigRow
const optionsFor = (setting: ConfigSetting) =>
  setting.key === "TODO_REMINDER_STYLE" ? reminderStyleOptions.value : undefined;

const growthRange = ref<[number, number] | null>(null);

// 换算在后端（唯一真相源），这里只负责把结果贴出来
const refreshGrowthRange = async () => {
  const minutes = Number(findSetting(INTERVAL_KEY)?.value);
  if (!Number.isFinite(minutes) || minutes <= 0) {
    growthRange.value = null;
    return;
  }
  try {
    growthRange.value = await previewProactiveInterestRange(minutes);
  } catch (error: any) {
    console.error("兴趣增长范围预览失败:", error.message);
    growthRange.value = null;
  }
};

watch(() => findSetting(INTERVAL_KEY)?.value, refreshGrowthRange);

let saving = false;
let pendingSave = false;
let saveTimer: ReturnType<typeof setTimeout> | null = null;
let statusTimer: ReturnType<typeof setTimeout> | null = null;
const saveStatus = reactive({
  message: "",
  color: "#addab8",
});

const saveSettings = async () => {
  if (saving) {
    pendingSave = true;
    return;
  }
  const all = groups.value.flatMap((group) => group.sub.settings);
  if (!all.length) return;

  saving = true;
  saveStatus.message = "";
  try {
    await saveConfigSettings(all);
    // 保存成功后实时重载主动系统，让新配置立即生效
    await reloadProactiveSystem();
    saveStatus.message = t("ui.proactivePage.success");
    saveStatus.color = "#addab8";
  } catch (error: any) {
    saveStatus.message = t("ui.proactivePage.error", { message: error.message });
    saveStatus.color = "#fca5a5";
  } finally {
    saving = false;
    if (pendingSave) {
      pendingSave = false;
      scheduleSave();
    } else {
      if (statusTimer) clearTimeout(statusTimer);
      statusTimer = setTimeout(() => {
        statusTimer = null;
        saveStatus.message = "";
      }, 5000);
    }
  }
};

const scheduleSave = () => {
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = null;
    void saveSettings();
  }, 300);
};

const updateSetting = (setting: ConfigSetting, value: string) => {
  if (setting.value === value) return;
  setting.value = value;
  scheduleSave();
};

onMounted(async () => {
  await loadConfigTree();
  await refreshGrowthRange();
});

onBeforeUnmount(() => {
  if (saveTimer) clearTimeout(saveTimer);
  if (statusTimer) clearTimeout(statusTimer);
});
</script>
