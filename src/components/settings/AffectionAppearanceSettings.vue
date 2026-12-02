<template>
  <div class="grid gap-3">
    <label class="grid gap-1 text-sm text-white/85">
      <span>{{ t("ui.affection.themeLabel") }}</span>
      <select v-model="appearance.affectionTheme" class="glass-input select-dark cursor-pointer">
        <option v-for="theme in affectionThemes" :key="theme" :value="theme">
          {{ t("ui.affection.themes." + theme) }}
        </option>
      </select>
    </label>
    <label class="grid gap-1 text-sm text-white/85">
      <span>{{ t("ui.affection.colorModeLabel") }}</span>
      <select
        v-model="appearance.affectionColorMode"
        class="glass-input select-dark cursor-pointer"
      >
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
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import {
  affectionThemes,
  affectionColorModes,
  useAppearanceStore,
} from "@/stores/modules/appearance";

const { t } = useI18n();
const appearance = useAppearanceStore();
</script>
