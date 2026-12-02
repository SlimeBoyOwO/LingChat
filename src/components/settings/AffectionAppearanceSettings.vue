<template>
  <label class="grid gap-1 text-sm text-white/85">
    <span>{{ t("ui.affection.colorModeLabel") }}</span>
    <select v-model="appearance.affectionColorMode" class="glass-input select-dark cursor-pointer">
      <option v-for="mode in affectionColorModes" :key="mode" :value="mode">
        {{
          mode === "pet"
            ? t("ui.affection.colorModes.pet", {
                mode: t("ui.affection.colorModes." + (appearance.petDarkMode ? "dark" : "light")),
              })
            : t("ui.affection.colorModes." + mode)
        }}
      </option>
    </select>
  </label>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { affectionColorModes, useAppearanceStore } from "@/stores/modules/appearance";

const { t } = useI18n();
const appearance = useAppearanceStore();
</script>
