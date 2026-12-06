<template>
  <div
    class="stage-card stage-card-link flex items-center gap-3 px-4 py-3 aria-[current=true]:border-(--stage-accent)/60 aria-[current=true]:bg-white/10"
    :aria-current="selected ? 'true' : undefined"
    @click="emit('edit')"
  >
    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-2">
        <span class="truncate text-sm font-semibold text-(--ink)">{{ label }}</span>
        <span class="shrink-0 rounded bg-white/10 px-1.5 py-0.5 text-[11px] text-(--muted)">{{
          tag
        }}</span>
      </div>
      <p class="mt-0.5 truncate text-xs text-(--muted)">{{ model }}</p>
      <div v-if="badges.length" class="mt-1.5 flex flex-wrap gap-1.5">
        <span
          v-for="badge in badges"
          :key="badge.label"
          class="rounded-full border border-(--rule) bg-white/5 px-2 py-0.5 text-[11px]"
          :class="badge.className"
          >{{ badge.label }}</span
        >
      </div>
    </div>
    <div class="flex shrink-0" @click.stop>
      <button
        type="button"
        class="stage-icon-btn"
        :title="$t('settings.llmProviders.action.edit')"
        @click="emit('edit')"
      >
        <Pencil :size="15" />
      </button>
      <button
        type="button"
        class="stage-icon-btn"
        :title="$t('settings.llmProviders.action.test')"
        @click="emit('test')"
      >
        <FlaskConical :size="15" />
      </button>
      <button
        type="button"
        class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300"
        :title="$t('settings.llmProviders.action.delete')"
        @click="emit('remove')"
      >
        <Trash2 :size="15" />
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { FlaskConical, Pencil, Trash2 } from "@lucide/vue";

/** 模型列表中的一项：名称、提供商、模型与用途标记，右侧为编辑 / 测试 / 删除 */
defineProps<{
  label: string;
  tag: string;
  model: string;
  badges: { label: string; className: string }[];
  selected: boolean;
}>();
const emit = defineEmits<{ edit: []; test: []; remove: [] }>();
</script>
