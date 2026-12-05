<template>
  <Teleport to="body">
    <Transition name="modal" appear>
      <div
        v-if="show"
        class="fixed inset-0 z-9999 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm"
        @click.self="$emit('close')"
        @keydown.esc.stop.prevent="$emit('close')"
      >
        <SettingsModalLayout
          :title="$t('settings.sound.smart.title')"
          :subtitle="$t('settings.sound.smart.enabledDesc')"
          @close="$emit('close')"
        >
          <template #icon><Wand2 :size="22" /></template>
          <template #sidebar>
            <SettingsSidebar v-model="tab" :tabs="tabs" :label="$t('settings.sound.smart.title')" />
          </template>

          <!-- 时段默认音乐 -->
          <div v-if="tab === 'time'" class="space-y-3">
            <Toggle
              :checked="config.timeSlots.enabled"
              @change="(v: boolean) => (config.timeSlots.enabled = v)"
            >
              <span class="font-semibold text-white/85">{{
                $t("settings.sound.smart.timeSlots")
              }}</span>
              <span class="block text-xs text-white/45">{{
                $t("settings.sound.smart.timeSlotsDesc")
              }}</span>
            </Toggle>
            <div
              class="space-y-2 transition-opacity"
              :class="{ 'pointer-events-none opacity-40': !config.timeSlots.enabled }"
            >
              <div
                v-for="(slot, index) in config.timeSlots.slots"
                :key="index"
                class="flex flex-wrap items-center gap-2 rounded-xl border border-white/10 bg-white/5 px-3 py-2"
              >
                <input v-model="slot.start" type="time" class="time-input" />
                <span class="text-white/40">—</span>
                <input v-model="slot.end" type="time" class="time-input" />
                <span class="min-w-0 flex-1 truncate text-xs text-white/60">{{
                  summary(slot.music, [])
                }}</span>
                <button class="row-btn" @click="editSlot(index)">
                  {{ $t("settings.sound.smart.edit") }}
                </button>
                <button
                  class="rounded-md p-1 text-red-300/80 hover:bg-red-500/20"
                  :title="$t('settings.sound.common.delete')"
                  @click="config.timeSlots.slots.splice(index, 1)"
                >
                  <Trash2 :size="14" />
                </button>
              </div>
              <button class="row-btn" @click="addSlot">
                + {{ $t("settings.sound.smart.addSlot") }}
              </button>
            </div>
          </div>

          <!-- 氛围选曲 -->
          <div v-else-if="tab === 'agent'" class="space-y-3">
            <Toggle
              :checked="config.agent.enabled"
              @change="(v: boolean) => (config.agent.enabled = v)"
            >
              <span class="font-semibold text-white/85">{{
                $t("settings.sound.smart.agent")
              }}</span>
              <span class="block text-xs text-white/45">{{
                $t("settings.sound.smart.agentDesc")
              }}</span>
            </Toggle>
            <div
              class="space-y-2 transition-opacity"
              :class="{ 'pointer-events-none opacity-40': !config.agent.enabled }"
            >
              <label
                v-for="field in agentFields"
                :key="field.key"
                class="flex items-center gap-3 rounded-xl border border-white/10 bg-white/5 px-3 py-2"
              >
                <span class="min-w-0 flex-1">
                  <span class="block text-sm text-gray-200">{{ field.label }}</span>
                  <span class="block text-xs text-white/45">{{ field.hint }}</span>
                </span>
                <input
                  :value="config.agent[field.key]"
                  type="number"
                  :min="field.min"
                  :max="field.max"
                  class="time-input w-20 text-center"
                  @change="setAgentField(field, ($event.target as HTMLInputElement).value)"
                />
              </label>
            </div>
          </div>

          <!-- 天气 / 氛围粒子 / 场景 -->
          <div v-else class="space-y-3">
            <Toggle
              :checked="config.ambience.enabled"
              @change="(v: boolean) => (config.ambience.enabled = v)"
            >
              <span class="font-semibold text-white/85">{{
                $t("settings.sound.smart.ambience")
              }}</span>
              <span class="block text-xs text-white/45">{{
                $t("settings.sound.smart.ambienceDesc")
              }}</span>
            </Toggle>
            <div
              class="space-y-1.5 transition-opacity"
              :class="{ 'pointer-events-none opacity-40': !config.ambience.enabled }"
            >
              <p v-if="!targets.length" class="py-6 text-center text-sm text-white/35">
                {{ $t("settings.sound.smart.noScenes") }}
              </p>
              <div
                v-for="target in targets"
                :key="target.key"
                class="flex items-center gap-2 rounded-xl border border-white/10 bg-white/5 px-3 py-2"
              >
                <Icon
                  v-if="target.icon === 'background'"
                  icon="background"
                  :size="16"
                  class="shrink-0 text-white/70"
                />
                <component :is="target.icon" v-else :size="16" class="shrink-0 text-white/70" />
                <span class="w-28 shrink-0 truncate text-sm text-gray-200">{{ target.label }}</span>
                <span class="min-w-0 flex-1 truncate text-xs text-white/50">{{
                  bindingSummary(target.key)
                }}</span>
                <button class="row-btn" @click="editBinding(target.key, target.label)">
                  {{ $t("settings.sound.smart.edit") }}
                </button>
                <button
                  v-if="config.ambience.bindings[target.key]"
                  class="rounded-md p-1 text-red-300/80 hover:bg-red-500/20"
                  :title="$t('settings.sound.smart.clear')"
                  @click="delete config.ambience.bindings[target.key]"
                >
                  <X :size="14" />
                </button>
              </div>
            </div>
          </div>
        </SettingsModalLayout>
      </div>
    </Transition>
  </Teleport>

  <AudioPickerModal
    :value="editing?.value ?? null"
    :title="editing?.title ?? ''"
    :allow-ambient="editing?.allowAmbient ?? false"
    @close="editing = null"
    @save="(v) => editing?.apply(v)"
  />
</template>

<script setup lang="ts">
import { computed, ref, watch, type Component } from "vue";
import { useI18n } from "vue-i18n";
import { Trash2, Wand2, X } from "@lucide/vue";
import { Icon, Toggle } from "../../base";
import SettingsModalLayout from "@/components/ui/SettingsModalLayout.vue";
import SettingsSidebar from "@/components/ui/SettingsSidebar.vue";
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

const props = defineProps<{ show: boolean }>();
defineEmits<{ close: [] }>();
const { t } = useI18n();

type Tab = "time" | "agent" | "weather" | "particle" | "scene";
const tab = ref<Tab>("time");
const tabs = computed<{ id: Tab; label: string }[]>(() => [
  { id: "time", label: t("settings.sound.smart.timeSlots") },
  { id: "agent", label: t("settings.sound.smart.agent") },
  { id: "weather", label: t("settings.sound.smart.weather") },
  { id: "particle", label: t("settings.sound.smart.particle") },
  { id: "scene", label: t("settings.sound.smart.scene") },
]);

const scenes = ref<SceneInfo[]>([]);

watch(
  () => props.show,
  async (show) => {
    if (!show) return;
    await loadSmartMusicConfig();
    const [s] = await Promise.all([listScenes().catch(() => []), refreshAudioNames()]);
    scenes.value = s;
  },
  { immediate: true },
);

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
  switch (tab.value) {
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
    },
  };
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

<style scoped>
@reference "tailwindcss";

.time-input {
  @apply rounded-md border border-white/15 bg-black/30 px-2 py-1 text-xs text-white;
  color-scheme: dark;
}
.row-btn {
  @apply shrink-0 rounded-md border border-white/15 bg-white/10 px-2 py-1 text-xs text-white/75 hover:bg-white/20;
}
</style>
