<template>
  <header
    class="flex h-12 shrink-0 items-center justify-between border-b border-(--rule) px-4 select-none"
    data-tauri-drag-region
  >
    <div class="pointer-events-none flex items-center gap-2.5">
      <div class="h-5 w-1.5 skew-x-[-15deg] rounded-sm bg-sky-400"></div>
      <div class="flex items-baseline gap-2">
        <h1 class="m-0 text-[15px] font-bold tracking-wide text-(--ink)">
          Lingchat-Pal
          <span class="text-[13px] font-semibold text-(--muted)">{{
            $t("pet.header.console")
          }}</span>
        </h1>
        <p class="m-0 font-mono text-[9px] font-bold tracking-widest text-sky-500 uppercase">
          Configuration Panel
        </p>
      </div>
    </div>

    <div class="flex items-center gap-1">
      <button
        type="button"
        @click="$emit('toggleTheme')"
        class="stage-icon-btn pointer-events-auto"
      >
        <Sun v-if="isDarkMode" class="h-4 w-4 text-amber-300" />
        <Moon v-else class="h-4 w-4" />
      </button>
      <button
        type="button"
        @click="$emit('closeWindow')"
        class="pointer-events-auto grid size-8 shrink-0 place-items-center rounded-full text-(--muted) transition-colors hover:bg-rose-500/15 hover:text-rose-500"
      >
        <X class="h-4 w-4" />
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
