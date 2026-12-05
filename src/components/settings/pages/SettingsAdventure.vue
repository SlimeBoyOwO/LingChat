<template>
  <MenuPage>
    <MenuItem :title="$t('nav.adventure')">
      <template #header><BookHeart :size="20" /></template>
      <AffectionPanel entry="stories" />
    </MenuItem>
    <MenuItem :title="$t('settings.adventure.album.title')">
      <template #header><Images :size="20" /></template>
      <AlbumPanel />
    </MenuItem>
  </MenuPage>
</template>

<script setup lang="ts">
import { BookHeart, Images } from "@lucide/vue";
import { MenuPage, MenuItem } from "../../ui";
import AffectionPanel from "@/components/tools/AffectionPanel.vue";
import AlbumPanel from "./Adeventure/AlbumPanel.vue";
</script>
