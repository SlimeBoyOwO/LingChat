<template>
  <div class="space-y-7">
    <!-- 时段默认音乐 -->
    <template v-if="tab === 'time'">
      <div class="stage-list">
        <GlassRow
          :title="$t('settings.sound.smart.timeSlots')"
          :desc="$t('settings.sound.smart.timeSlotsDesc')"
        >
          <Toggle
            :checked="config.timeSlots.enabled"
            @change="(v: boolean) => (config.timeSlots.enabled = v)"
          />
        </GlassRow>
      </div>
      <div
        class="space-y-3 transition-opacity"
        :class="{ 'pointer-events-none opacity-40': !config.timeSlots.enabled }"
      >
        <div v-if="config.timeSlots.slots.length" class="stage-list">
          <div
            v-for="(slot, index) in config.timeSlots.slots"
            :key="index"
            class="flex flex-wrap items-center gap-2 px-4 py-3 md:px-5"
          >
            <input v-model="slot.start" type="time" class="stage-field w-auto px-2.5 py-1.5" />
            <span class="text-(--muted)">—</span>
            <input v-model="slot.end" type="time" class="stage-field w-auto px-2.5 py-1.5" />
            <span class="min-w-0 flex-1 truncate text-xs text-(--muted)">{{
              summary(slot.music, [])
            }}</span>
            <button type="button" class="stage-btn" @click="editSlot(index)">
              {{ $t("settings.sound.smart.edit") }}
            </button>
            <button
              type="button"
              class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300"
              :title="$t('settings.sound.common.delete')"
              @click="config.timeSlots.slots.splice(index, 1)"
            >
              <Trash2 :size="15" />
            </button>
          </div>
        </div>
        <button type="button" class="stage-btn" @click="addSlot">
          <Plus :size="15" /> {{ $t("settings.sound.smart.addSlot") }}
        </button>
      </div>
    </template>

    <!-- 氛围选曲 -->
    <template v-else-if="tab === 'agent'">
      <div class="stage-list">
        <GlassRow
          :title="$t('settings.sound.smart.agent')"
          :desc="$t('settings.sound.smart.agentDesc')"
        >
          <Toggle :checked="config.agent.enabled" @change="setAgentEnabled" />
        </GlassRow>
      </div>
      <div
        class="stage-list transition-opacity"
        :class="{ 'pointer-events-none opacity-40': !config.agent.enabled }"
      >
        <GlassRow
          v-for="field in agentFields"
          :key="field.key"
          :title="field.label"
          :desc="field.hint"
        >
          <input
            :value="config.agent[field.key]"
            type="number"
            :min="field.min"
            :max="field.max"
            class="stage-field w-20 px-2 py-1.5 text-center"
            @change="setAgentField(field, ($event.target as HTMLInputElement).value)"
          />
        </GlassRow>
      </div>
    </template>

    <!-- 天气 / 氛围粒子 / 场景 -->
    <template v-else>
      <div class="stage-list">
        <GlassRow
          :title="$t('settings.sound.smart.ambience')"
          :desc="$t('settings.sound.smart.ambienceDesc')"
        >
          <Toggle
            :checked="config.ambience.enabled"
            @change="(v: boolean) => (config.ambience.enabled = v)"
          />
        </GlassRow>
      </div>
      <div
        class="transition-opacity"
        :class="{ 'pointer-events-none opacity-40': !config.ambience.enabled }"
      >
        <p v-if="!targets.length" class="py-6 text-center text-sm text-(--muted)">
          {{ $t("settings.sound.smart.noScenes") }}
        </p>
        <div v-else class="stage-list">
          <div
            v-for="target in targets"
            :key="target.key"
            class="flex items-center gap-3 px-4 py-2.5 md:px-5"
          >
            <Icon
              v-if="target.icon === 'background'"
              icon="background"
              :size="16"
              class="shrink-0 text-(--muted)"
            />
            <component :is="target.icon" v-else :size="16" class="shrink-0 text-(--muted)" />
            <span class="w-28 shrink-0 truncate text-sm">{{ target.label }}</span>
            <span
              class="min-w-0 flex-1 truncate text-xs"
              :class="
                config.ambience.bindings[target.key] ? 'text-(--stage-accent)' : 'text-(--muted)'
              "
              >{{ bindingSummary(target.key) }}</span
            >
            <button type="button" class="stage-btn" @click="editBinding(target.key, target.label)">
              {{ $t("settings.sound.smart.edit") }}
            </button>
            <button
              v-if="config.ambience.bindings[target.key]"
              type="button"
              class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300"
              :title="$t('settings.sound.smart.clear')"
              @click="delete config.ambience.bindings[target.key]"
            >
              <X :size="15" />
            </button>
            <span v-else class="size-8 shrink-0" />
          </div>
        </div>
      </div>
    </template>

    <AudioPickerModal
      :value="editing?.value ?? null"
      :title="editing?.title ?? ''"
      :allow-ambient="editing?.allowAmbient ?? false"
      @close="editing = null"
      @save="(v) => editing?.apply(v)"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, type Component } from "vue";
import { useI18n } from "vue-i18n";
import { Plus, Trash2, X } from "@lucide/vue";
import { Icon, Toggle } from "../../base";
import GlassRow from "@/components/ui/GlassRow.vue";
import AudioPickerModal from "./AudioPickerModal.vue";
import {
  audioLabel,
  bindingKey,
  loadSmartMusicConfig,
  refreshAudioNames,
  setBinding,
  smartMusicConfig as config,
  type AudioBinding,
} from "@/composables/useSmartMusic";
import { PARTICLE_EFFECTS, WEATHER_EFFECTS } from "@/components/game/standard/particles";
import { particleIcon, weatherIcon } from "@/components/game/standard/particles/icons";
import { listScenes, type SceneInfo } from "@/api/services/scene";
import { unlockAchievement } from "@/api/services/achievement";

export type SmartMusicTab = "time" | "agent" | "weather" | "particle" | "scene";

/** 智能音乐的分类内容，分类由声音设置页左侧的二级目录切换 */
const props = defineProps<{ tab: SmartMusicTab }>();
const { t } = useI18n();

const scenes = ref<SceneInfo[]>([]);

onMounted(async () => {
  await loadSmartMusicConfig();
  const [s] = await Promise.all([listScenes().catch(() => []), refreshAudioNames()]);
  scenes.value = s;
});

function summary(music: string[], ambients: string[]) {
  const parts: string[] = [];
  if (music.length) parts.push(`♪ ${music.map(audioLabel).join("、")}`);
  if (ambients.length) parts.push(`≈ ${ambients.map(audioLabel).join("、")}`);
  return parts.join("  ·  ") || t("settings.sound.smart.unset");
}

function bindingSummary(key: string) {
  const binding = config.value.ambience.bindings[key];
  return binding ? summary(binding.music, binding.ambients) : t("settings.sound.smart.unset");
}

/** 列表条目；icon 为 "background" 时用设置导航里背景页的图标 */
const targets = computed<{ key: string; label: string; icon: Component | "background" }[]>(() => {
  switch (props.tab) {
    case "weather":
      return WEATHER_EFFECTS.map((e) => ({
        key: bindingKey("weather", e.key),
        label: t(`settings.background.weather.${e.i18n}`),
        icon: weatherIcon(e.key),
      }));
    case "particle":
      return PARTICLE_EFFECTS.map((e) => ({
        key: bindingKey("particle", e.key),
        label: t(`settings.background.particle.${e.i18n}`),
        icon: particleIcon(e.key),
      }));
    case "scene":
      return scenes.value.map((s) => ({
        key: bindingKey("scene", s.id),
        label: s.scene_name,
        icon: "background" as const,
      }));
    default:
      return [];
  }
});

const editing = ref<{
  title: string;
  value: AudioBinding;
  allowAmbient: boolean;
  apply: (v: AudioBinding) => void;
} | null>(null);

function editBinding(key: string, label: string) {
  editing.value = {
    title: label,
    value: config.value.ambience.bindings[key] ?? { music: [], ambients: [] },
    allowAmbient: true,
    apply: (v) => setBinding(key, v),
  };
}

function editSlot(index: number) {
  const slot = config.value.timeSlots.slots[index];
  editing.value = {
    title: `${slot.start} — ${slot.end}`,
    value: { music: slot.music, ambients: [] },
    allowAmbient: false,
    apply: (v) => {
      slot.music = v.music;
      if (v.music.length) unlockAchievement("time_slot_music").catch(console.error);
    },
  };
}

function setAgentEnabled(value: boolean) {
  config.value.agent.enabled = value;
  if (value) unlockAchievement("ai_ambient_music").catch(console.error);
}

type AgentField = { key: "interval" | "window" | "ragThreshold"; min: number; max: number };
const agentFields = computed(() =>
  (
    [
      { key: "interval", min: 1, max: 50, i18n: "agentInterval" },
      { key: "window", min: 5, max: 200, i18n: "agentWindow" },
      { key: "ragThreshold", min: 3, max: 50, i18n: "agentRag" },
    ] as const
  ).map((f) => ({
    ...f,
    label: t(`settings.sound.smart.${f.i18n}`),
    hint: t(`settings.sound.smart.${f.i18n}Hint`),
  })),
);

function setAgentField(field: AgentField, raw: string) {
  const value = Math.round(Number(raw)) || field.min;
  config.value.agent[field.key] = Math.min(field.max, Math.max(field.min, value));
}

function addSlot() {
  config.value.timeSlots.slots.push({ start: "22:00", end: "06:00", music: [] });
}
</script>
