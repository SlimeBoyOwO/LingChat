<template>
  <section
    v-if="state"
    class="mx-3 mb-2 shrink-0 rounded-lg bg-white/5 px-3 py-2 text-xs text-white/70"
  >
    <div class="flex items-center gap-2">
      <Toggle :checked="state.enabled" :disabled="saving || !store.available" @change="toggle">
        自动小剧情
      </Toggle>
      <label class="ml-auto flex items-center gap-1">
        每
        <ToolInput
          class="mt-0 w-12 px-1 py-0.5 text-center"
          type="number"
          min="1"
          max="100"
          :model-value="state.interval"
          :disabled="saving"
          aria-label="生成小剧本的对话轮数间隔"
          @change="changeInterval"
        />
        轮准备
      </label>
    </div>
    <p class="mt-1.5 text-white/80" role="status">{{ status }}</p>
    <p v-if="state.notice" class="mt-1 text-white/60">{{ state.notice }}</p>
    <p v-if="state.lastError" class="mt-1 text-amber-200/80" role="alert">{{ state.lastError }}</p>
    <details v-if="state.title" class="mt-2">
      <summary class="cursor-pointer text-sky-200">剧情大纲 · {{ state.title }}</summary>
      <div class="mt-2 max-h-48 space-y-2 overflow-y-auto whitespace-pre-wrap">
        <p>{{ state.outline || "这份旧草稿没有保存大纲，以下是开场要求。" }}</p>
        <p v-if="state.opening" class="text-white/50">开场要求：{{ state.opening }}</p>
      </div>
    </details>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useDirectorStore } from "@/stores/modules/director";
import Toggle from "@/components/base/widget/Toggle.vue";
import ToolInput from "@/components/settings/tools/fields/ToolInput.vue";

const store = useDirectorStore();
const state = computed(() => store.autoStory);
const saving = ref(false);
const status = computed(() => {
  const story = state.value;
  if (!story?.enabled) return "开启后根据聊天准备小剧情，并自动寻找自然的接入时机。";
  const labels = {
    idle: `等待生成 · ${story.completedRounds}/${story.interval} 轮`,
    generating: "正在生成剧本… · 聊天可以继续",
    ready: `剧本已就绪：《${story.title}》· 等待衔接`,
    transition: `正在引导过渡：《${story.title}》`,
    entering: `即将进入：《${story.title}》· 等待当前对话结束`,
    playing: `剧本进行中：《${story.title}》`,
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
function toggle(enabled: boolean) {
  void save(enabled, state.value?.interval ?? 8);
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
