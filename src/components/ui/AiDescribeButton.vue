<template>
  <button
    type="button"
    :disabled="loading || disabled"
    :title="title"
    class="inline-flex items-center gap-1 rounded-lg border border-indigo-400/30 bg-indigo-500/15 px-2 py-1 text-xs text-indigo-200 transition-colors hover:bg-indigo-500/30 disabled:cursor-not-allowed disabled:opacity-40"
  >
    <LoaderCircle v-if="loading" :size="12" class="animate-spin" />
    <Sparkles v-else :size="12" />
    {{ loading ? $t("settings.shared.aiGenerating") : $t("settings.shared.aiGenerate") }}
  </button>
</template>

<script setup lang="ts">
import { LoaderCircle, Sparkles } from "@lucide/vue";

defineProps<{ loading?: boolean; disabled?: boolean; title?: string }>();
</script>
