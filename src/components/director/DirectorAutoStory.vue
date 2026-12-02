<template>
  <section
    v-if="state"
    class="mx-3 mb-2 shrink-0 rounded-lg bg-white/5 px-3 py-2 text-xs text-white/70"
  >
    <div class="flex items-center gap-2">
      <label class="flex cursor-pointer items-center gap-2">
        <input
          type="checkbox"
          :checked="state.enabled"
          :disabled="saving || !store.available"
          @change="toggle"
        />
        自动小剧情
      </label>
      <label class="ml-auto flex items-center gap-1">
        每
        <input
          class="w-12 rounded bg-black/20 px-1 py-0.5 text-center"
          type="number"
          min="1"
          max="100"
          :value="state.interval"
          :disabled="saving"
          aria-label="生成小剧本的对话轮数间隔"
          @change="changeInterval"
        />
        轮准备
      </label>
    </div>
    <p class="mt-1.5 text-white/45">{{ status }}</p>
    <p v-if="state.lastError" class="mt-1 text-amber-200/80">{{ state.lastError }}</p>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useDirectorStore } from "@/stores/modules/director";

const store = useDirectorStore();
const state = computed(() => store.autoStory);
const saving = ref(false);
const status = computed(() => {
  const story = state.value;
  if (!story?.enabled) return "开启后根据聊天准备小剧情，并自动寻找自然的接入时机。";
  const labels = {
    idle: `正常聊天 · ${story.completedRounds}/${story.interval} 轮`,
    generating: "正在后台准备，聊天可以继续",
    ready: "剧情已就绪，将根据下一轮聊天寻找衔接时机",
    transition: "结合当前聊天逐轮铺垫",
    entering: "等待本轮对话自然结束",
    playing: "小剧情进行中",
    interrupted: "剧情已中断；关闭后重新开启可继续准备新的剧情",
  };
  return labels[story.phase];
});

async function save(enabled: boolean, interval: number) {
  if (saving.value) return;
  saving.value = true;
  try {
    await store.configureAutoStory(enabled, interval);
  } finally {
    saving.value = false;
  }
}
function toggle(event: Event) {
  void save((event.target as HTMLInputElement).checked, state.value?.interval ?? 8);
}
function changeInterval(event: Event) {
  const input = event.target as HTMLInputElement;
  const interval = Number(input.value);
  if (!Number.isInteger(interval) || interval < 1 || interval > 100) {
    input.value = String(state.value?.interval ?? 8);
    return;
  }
  void save(state.value?.enabled ?? false, interval);
}
</script>
