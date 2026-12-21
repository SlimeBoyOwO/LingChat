<template>
  <label class="block">
    <span class="text-brand flex items-center gap-1.5 text-sm font-medium">
      <span>{{ label }}</span>
      <ToolHelpPopover v-if="hint" :text="hint" />
    </span>
    <slot />
  </label>
</template>

<script setup lang="ts">
import ToolHelpPopover from "@/components/settings/tools/ToolHelpPopover.vue";
defineProps<{
  label: string;
  hint?: string;
}>();
</script>
