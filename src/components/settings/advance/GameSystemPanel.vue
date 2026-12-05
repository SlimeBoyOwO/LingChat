<template>
  <div class="space-y-7">
    <GlassSection :title="$t('advance.affection.title')">
      <GlassRow
        :title="$t('advance.affection.toggle')"
        :desc="$t('advance.affection.desc', { tab: $t('nav.text') })"
      >
        <Toggle
          :key="affectionEpoch"
          :checked="affectionEnabled"
          :disabled="!affectionSetting"
          @change="onAffectionToggle"
        />
      </GlassRow>
    </GlassSection>

    <GlassSection
      v-if="memory"
      :title="$t('advance.game.memory')"
      :desc="$t('settings.advanceOther.subcategoryDescs.记忆系统')"
    >
      <ConfigRow
        v-for="setting in memory.settings"
        :key="setting.key"
        :setting="setting"
        @update="(v) => (setting.value = v)"
      />
    </GlassSection>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Toggle } from "@/components/base";
import GlassRow from "@/components/ui/GlassRow.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import ConfigRow from "./ConfigRow.vue";
import { findSetting, saveConfigValue } from "./configTree";
import { useDialogStore } from "@/stores/modules/ui/dialog";

/** 游戏系统：好感度总开关即时生效；永久记忆与全部设置中的记忆系统共用同一组设置项，由标题栏保存 */
defineProps<{
  memory?: { settings: { key: string; value: string; type: string; description: string }[] };
}>();

const { t } = useI18n();
const dialogStore = useDialogStore();

const affectionSetting = computed(() => findSetting("affection.enabled"));
const affectionEnabled = computed(() => affectionSetting.value?.value !== "false");
// 取消确认或写入失败时递增，让开关回到原状态
const affectionEpoch = ref(0);

// 关闭会停用好感度评估与面板，保留确认防止误触；保存即热生效无需重启
async function onAffectionToggle(enabled: boolean) {
  if (!(await dialogStore.confirm(t("advance.affection.confirm")))) {
    affectionEpoch.value++;
    return;
  }
  try {
    await saveConfigValue("affection.enabled", String(enabled));
  } catch (e) {
    console.error("切换好感度系统失败:", e);
    affectionEpoch.value++;
    dialogStore.alert(t("advance.affection.failed"));
  }
}
</script>
