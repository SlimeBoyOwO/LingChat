<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit class="max-w-[1240px]" pane="main" :title="$t('settings.log.title')" fill>
      <template #lead>
        <ScrollText :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
      </template>
      <LogConsole />
    </GlassSplit>
  </div>
</template>

<script setup lang="ts">
import { ScrollText } from "@lucide/vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import LogConsole from "./LogConsole.vue";
</script>
