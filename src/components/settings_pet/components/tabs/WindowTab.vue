<template>
  <article class="flex h-full w-full flex-col">
    <!-- 完美保留你原有的 Header 风格 -->
    <header
      class="mb-6 flex shrink-0 items-end justify-between border-b-2 pb-2 transition-colors"
      :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
    >
      <div>
        <h2
          class="mb-1 text-xl font-black tracking-wide transition-colors"
          :class="isDarkMode ? 'text-slate-100' : 'text-slate-800'"
        >
          {{ $t("pet.window.title") }}
        </h2>
        <p
          class="text-xs font-medium transition-colors"
          :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
        >
          {{ $t("pet.window.desc") }}
        </p>
      </div>
      <span
        class="font-mono text-4xl font-bold uppercase italic transition-colors select-none"
        :class="isDarkMode ? 'text-slate-600' : 'text-sky-200/70'"
      >
        SET
      </span>
    </header>

    <div class="proactive-settings flex flex-1 flex-col gap-3 pb-4" :class="{ dark: isDarkMode }">
      <!-- 每个设置项一张玻璃卡片，浅色玻璃下覆写通用设置项的深色文字与输入框 -->
      <div
        v-for="setting in settings"
        :key="setting.key"
        class="setting-card rounded-xl border p-4 shadow-sm backdrop-blur-sm transition-colors duration-300"
        :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
      >
        <SettingItem
          :setting="setting"
          :options="optionsFor(setting)"
          @update:value="(value) => (setting.value = value)"
        />
      </div>

      <!-- 保存操作栏 -->
      <div
        class="mt-2 flex shrink-0 flex-wrap items-center justify-between gap-3 rounded-xl border p-4 shadow-sm backdrop-blur-sm transition-colors duration-300"
        :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/50' : 'border-sky-200/70 bg-white/60'"
      >
        <div class="flex flex-col gap-1.5">
          <span class="font-mono text-[10px] font-bold tracking-wider text-indigo-400">
            ACTION LOGIC
          </span>
          <h3
            class="text-[15px] font-bold transition-colors"
            :class="isDarkMode ? 'text-slate-200' : 'text-slate-700'"
          >
            {{ $t("pet.window.applyTitle") }}
          </h3>
          <p
            class="text-xs transition-colors"
            :style="saveStatus.message ? { color: saveStatus.color } : {}"
            :class="!saveStatus.message ? (isDarkMode ? 'text-slate-400' : 'text-slate-500') : ''"
          >
            {{ saveStatus.message || $t("pet.window.applyDesc") }}
          </p>
        </div>

        <!-- 将原有的圆形 Anchor 换成同样风格的 Save 按钮 -->
        <button
          @click="saveSettings"
          class="flex h-11 cursor-pointer items-center justify-center rounded-full border border-sky-300/70 bg-sky-500/90 px-6 text-sm font-bold text-white shadow-sm transition-all hover:bg-sky-400 hover:shadow-md active:scale-95"
        >
          <Save class="mr-2 h-5 w-5" />
          {{ $t("pet.window.save") }}
        </button>
      </div>
    </div>
  </article>
</template>

<script setup lang="ts">
import { ref, onMounted, reactive, computed } from "vue";
import { useI18n } from "vue-i18n";
import { Save } from "@lucide/vue";
import { getEnvConfigByKey, saveEnvConfigSettings } from "../../../../api/services/config";
import { reloadProactiveSystem } from "../../../../api/services/schedule";
import type { ConfigItem } from "../../../../api/services/config";
import SettingItem from "../../../base/items/SettingItem.vue";

defineProps<{
  isDarkMode: boolean;
}>();

const settings = ref<Record<string, ConfigItem>>({});
const { t } = useI18n();
const saveStatus = reactive({
  message: "",
  color: "#10b981", // 成功颜色
});

const reminderStyleOptions = computed(() => [
  { value: "role", label: t("ui.proactivePage.todoReminderStyleRole") },
  { value: "toast", label: t("ui.proactivePage.todoReminderStyleToast") },
]);

// 二选一设置项：把选项按钮组的 options 传给 SettingItem
const optionsFor = (setting: ConfigItem) =>
  setting.key === "TODO_REMINDER_STYLE" ? reminderStyleOptions.value : undefined;

const saveSettings = async () => {
  const formData: Record<string, string> = {};
  Object.entries(settings.value).forEach(([key, config]) => {
    formData[key] = config.value;
  });

  saveStatus.message = t("pet.window.saving");
  saveStatus.color = "#6366f1"; // 靛蓝色提示

  try {
    saveStatus.message = (await saveEnvConfigSettings(formData)).message;
    saveStatus.color = "#10b981";
    reloadProactiveSystem();
    await loadConfig();
  } catch (error: any) {
    saveStatus.message = t("pet.window.error", { message: error.message });
    saveStatus.color = "#ef4444";
  } finally {
    setTimeout(() => {
      saveStatus.message = "";
    }, 5000);
  }
};

const loadConfig = async () => {
  const configKeys = [
    "ENABLE_PROACTIVE_SYSTEM",
    "MAX_PROACTIVE_TIMES",
    "PROACTIVE_EXPECTED_INTERVAL_MINUTES",
    "ENABLE_VISUAL_PRECEPTION",
    "SCREEN_WEIGHT",
    "ENABLE_TOPIC_CREATER",
    "TOPIC_WEIGHT",
    "ENABLE_TODO_PRECEPTION",
    "TODO_WEIGHT",
    "ENABLE_SCHEDULE_REMINDER",
    "ENABLE_IMPORTANT_DAY_REMINDER",
    "FORCE_SCHEDULE_REMINDER",
    "FORCE_TODO_REMINDER",
    "TODO_REMINDER_STYLE",
  ];

  for (const key of configKeys) {
    settings.value[key] = await getEnvConfigByKey(key);
  }
};

onMounted(async () => {
  loadConfig();
});
</script>

<style scoped>
/* 浅色玻璃卡片下覆写通用设置项的深色文字与输入框配色 */
.proactive-settings:not(.dark) .setting-card :deep(label) {
  color: #334155;
}
.proactive-settings:not(.dark) .setting-card :deep(input),
.proactive-settings:not(.dark) .setting-card :deep(textarea) {
  border-color: rgba(125, 211, 252, 0.5);
  background-color: rgba(255, 255, 255, 0.65);
  color: #1e293b;
}
.proactive-settings:not(.dark) .setting-card :deep(button:not(.bg-brand)) {
  border-color: rgba(125, 211, 252, 0.5);
  background-color: rgba(255, 255, 255, 0.55);
  color: #475569;
}
.proactive-settings:not(.dark) .setting-card :deep(button:not(.bg-brand):hover) {
  background-color: rgba(224, 242, 254, 0.9);
}
.proactive-settings:not(.dark) .setting-card :deep(label span.relative) {
  border-color: rgba(100, 116, 139, 0.4);
  background-color: rgba(148, 163, 184, 0.35);
}
.dark .setting-card :deep(label) {
  color: #bae6fd;
}
</style>
