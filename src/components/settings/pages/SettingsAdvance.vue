<template>
  <MenuPage>
    <div
      class="flex h-[85dvh] w-full flex-1 flex-col overflow-hidden rounded-lg bg-white/10 p-0 md:p-4"
    >
      <nav
        class="mb-5 flex shrink-0 items-center justify-between gap-1 overflow-x-auto select-none"
      >
        <button
          v-for="tab in tabs"
          :key="tab.id"
          type="button"
          :aria-pressed="advanceTab === tab.id"
          class="shrink-0 rounded-md px-4 py-1.5 text-sm font-medium whitespace-nowrap transition-colors duration-200"
          :class="
            advanceTab === tab.id
              ? 'bg-brand text-white shadow-[0_2px_8px_rgba(0,0,0,0.3)]'
              : 'text-white/60 hover:text-white/80'
          "
          @click="advanceTab = tab.id"
        >
          {{ $t(tab.label) }}
        </button>
      </nav>

      <!-- ====== 主菜单 ====== -->
      <div v-if="advanceTab === 'menu'" class="min-h-0 flex-1 overflow-y-auto">
        <SettingsAdvanceMenu @navigate="advanceTab = $event" />
      </div>

      <!-- ====== 大模型管理 ====== -->
      <div v-else-if="advanceTab === 'llm'" class="min-h-0 flex-1">
        <SettingsLlmProviders />
      </div>
      <div v-else-if="advanceTab === 'image'" class="min-h-0 flex-1">
        <SettingsImageProviders />
      </div>

      <!-- ====== 本地 TTS ====== -->
      <div v-else-if="advanceTab === 'tts'" class="min-h-0 flex-1">
        <SettingsTts />
      </div>

      <!-- ====== 语音识别 ====== -->
      <div v-else-if="advanceTab === 'asr'" class="min-h-0 flex-1">
        <SettingsAsr />
      </div>

      <!-- ====== 工具配置 ====== -->
      <div v-else-if="advanceTab === 'tools'" class="min-h-0 flex-1">
        <SettingsTools />
      </div>

      <!-- ====== 投影配置 ====== -->
      <div v-else-if="advanceTab === 'cast'" class="min-h-0 flex-1">
        <SettingsCast />
      </div>

      <!-- ====== 永久记忆调试 ====== -->
      <div v-else-if="advanceTab === 'memory'" class="min-h-0 flex-1">
        <SettingsMemoryDebug />
      </div>

      <!-- ====== 其他高级设置 ====== -->
      <div v-else class="min-h-0 flex-1">
        <SettingsAdvanceOther
          ref="advanceOtherRef"
          @remove-more-menu-from-b="emit('remove-more-menu-from-b')"
        />
      </div>
    </div>
  </MenuPage>
</template>

<script setup lang="ts">
import { ref, computed } from "vue";
import { MenuPage } from "../../ui";
import SettingsLlmProviders from "./SettingsLlmProviders.vue";
import SettingsImageProviders from "./SettingsImageProviders.vue";
import SettingsAdvanceMenu from "./SettingsAdvanceMenu.vue";
import SettingsTts from "./SettingsTts.vue";
import SettingsAsr from "./SettingsAsr.vue";
import SettingsMemoryDebug from "./SettingsMemoryDebug.vue";
import SettingsTools from "./SettingsTools.vue";
import SettingsAdvanceOther from "./SettingsAdvanceOther.vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import SettingsCast from "./SettingsCast.vue";

const uiStore = useUIStore();
const tabs = [
  { id: "menu", label: "advance.tabs.menu" },
  { id: "llm", label: "advance.tabs.llm" },
  { id: "image", label: "imageGeneration.provider" },
  { id: "tts", label: "advance.tabs.tts" },
  { id: "asr", label: "advance.tabs.asr" },
  { id: "tools", label: "advance.tabs.tools" },
  { id: "cast", label: "advance.tabs.cast" },
  { id: "other", label: "advance.tabs.other" },
] as const;

// 子标签状态放在 ui store，供「日程 → 工具调用」等入口直接跳转定位
const advanceTab = computed({
  get: () => uiStore.advanceTab,
  set: (tab: string) => {
    uiStore.advanceTab = tab;
  },
});

const advanceOtherRef = ref<InstanceType<typeof SettingsAdvanceOther> | null>(null);

const emit = defineEmits<{
  "remove-more-menu-from-b": [];
}>();

const addMoreMenu = () => {
  advanceOtherRef.value?.addMoreMenu();
};

defineExpose({
  addMoreMenu,
});
</script>
