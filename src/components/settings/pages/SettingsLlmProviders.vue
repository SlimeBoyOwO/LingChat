<template>
  <div class="flex h-full min-h-0 flex-1 overflow-hidden">
    <!-- 窄屏浏览编辑/测试面板时隐藏列表 -->
    <LlmProviderList
      v-show="!uiStore.isNarrowScreen || !panel"
      class="min-w-0 transition-all duration-300 ease-[cubic-bezier(0.18,0.89,0.32,1)]"
      :class="!uiStore.isNarrowScreen && panel ? 'w-[45%] border-e border-(--rule) pe-4' : 'w-full'"
      :selected-id="selectedId"
      @open="openPanel"
      @removed="onRemoved"
    />

    <Transition
      enter-active-class="transition duration-[350ms] ease-[cubic-bezier(0.18,0.89,0.32,1)]"
      enter-from-class="translate-x-10 opacity-0"
      leave-active-class="transition duration-[250ms] ease-[cubic-bezier(0.6,-0.28,0.74,0.05)]"
      leave-to-class="translate-x-10 opacity-0"
    >
      <div
        v-if="panel"
        class="flex min-h-0 min-w-0 flex-col"
        :class="uiStore.isNarrowScreen ? 'w-full' : 'w-[55%] ps-4'"
      >
        <ImageProviderPanel
          v-if="panel.kind === 'image'"
          :key="panelKey"
          :item="panel.item"
          :mode="panel.mode"
          @close="closePanel"
        />
        <LlmProviderPanel
          v-else
          :key="panelKey"
          :panel="panel"
          @close="closePanel"
          @saved="selectedId = $event"
        />
      </div>
    </Transition>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import ImageProviderPanel from "@/components/settings/image-generation/ImageProviderPanel.vue";
import LlmProviderList from "@/components/settings/llm-providers/LlmProviderList.vue";
import LlmProviderPanel from "@/components/settings/llm-providers/LlmProviderPanel.vue";
import type { ProviderPanel } from "@/components/settings/llm-providers/shared";

const uiStore = useUIStore();

const panel = ref<ProviderPanel | null>(null);
// 每次打开都换 key，让面板按新参数重新挂载
const panelKey = ref(0);
const selectedId = ref<string | null>(null);

function openPanel(next: ProviderPanel) {
  panel.value = next;
  panelKey.value++;
  selectedId.value = (next.kind === "image" ? next.item?.id : next.provider?.id) ?? null;
}

function closePanel() {
  panel.value = null;
  selectedId.value = null;
}

function onRemoved(id: string) {
  if (selectedId.value === id) closePanel();
}
</script>
