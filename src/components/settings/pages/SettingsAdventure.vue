<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit pane="main" class="max-w-[1240px]" :title="$t('nav.album')">
      <template #lead>
        <Images :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
      </template>
      <template #actions>
        <AffectionPanel entry="stories" />
      </template>
      <AlbumPanel />
    </GlassSplit>
  </div>
</template>

<script setup lang="ts">
import { Images } from "@lucide/vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import AffectionPanel from "@/components/tools/AffectionPanel.vue";
import AlbumPanel from "./Adeventure/AlbumPanel.vue";
</script>
