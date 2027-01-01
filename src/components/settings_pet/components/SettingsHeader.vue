<template>
  <header
    class="flex h-11 shrink-0 items-center justify-between border-b border-(--rule) px-3.5 select-none"
    data-tauri-drag-region
  >
    <div class="pointer-events-none flex min-w-0 items-center gap-2">
      <div class="h-4 w-[3px] shrink-0 rounded-full bg-(--accent-color)"></div>
      <h1 class="m-0 truncate text-[13px] font-bold tracking-wide text-(--ink)">
        Lingchat-Pal
        <span class="font-normal text-(--muted)">{{ $t("pet.header.console") }}</span>
      </h1>
    </div>

    <div class="flex shrink-0 items-center gap-0.5">
      <button
        type="button"
        @click="$emit('toggleTheme')"
        class="stage-icon-btn pointer-events-auto size-7"
      >
        <Sun v-if="isDarkMode" class="size-4 text-amber-300" />
        <Moon v-else class="size-4" />
      </button>
      <button
        type="button"
        @click="$emit('closeWindow')"
        class="pointer-events-auto grid size-7 shrink-0 place-items-center rounded-full text-(--muted) transition-colors hover:bg-rose-500/15 hover:text-rose-500"
      >
        <X class="size-4" />
      </button>
    </div>
  </header>
</template>

<script setup lang="ts">
import { Sun, Moon, X } from "@lucide/vue";

defineProps<{
  isDarkMode: boolean;
}>();

defineEmits<{
  toggleTheme: [];
  closeWindow: [];
}>();
</script>
