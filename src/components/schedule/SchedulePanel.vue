<template>
  <div class="flex flex-col gap-3">
    <Button
      type="nav"
      icon="schedule"
      :class="[
        'flex items-center gap-2 px-4 py-2 transition-colors',
        enabled ? 'text-[#4facfe]' : 'text-white',
      ]"
      @click="toggleEnabled"
      v-show="!uiStore.showSettings"
    >
      <h3 class="m-0 hidden text-lg font-bold xl:block">{{ $t("ui.schedulePanel.title") }}</h3>
    </Button>

    <GlassStage :open="enabled" :label="$t('ui.schedulePanel.title')" @close="enabled = false">
      <ScheduleContent class="max-w-[1240px]" />
    </GlassStage>
  </div>
</template>

<script setup lang="ts">
import { ref, watch } from "vue";
import Button from "@/components/base/widget/Button.vue";
import GlassStage from "@/components/ui/GlassStage.vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import ScheduleContent from "./ScheduleContent.vue";

const uiStore = useUIStore();

const enabled = ref(false);

function toggleEnabled() {
  enabled.value = !enabled.value;
}

watch(
  () => uiStore.showSettings,
  (show) => {
    if (show) enabled.value = false;
  },
);
</script>
