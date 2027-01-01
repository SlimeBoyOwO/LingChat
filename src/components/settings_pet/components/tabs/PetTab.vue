<template>
  <article class="flex w-full flex-1 flex-col gap-2.5">
    <header
      class="border-b pb-2 transition-colors"
      :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
    >
      <h2
        class="mb-0.5 text-[15px] font-bold tracking-wide transition-colors"
        :class="isDarkMode ? 'text-slate-100' : 'text-slate-800'"
      >
        {{ $t("pet.petTab.title") }}
      </h2>
      <p
        class="text-xs leading-snug font-medium transition-colors"
        :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
      >
        {{ $t("pet.petTab.desc") }}
      </p>
    </header>

    <div
      class="rounded-xl border p-3.5 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <div>
        <h3
          class="mb-0.5 flex items-center gap-1.5 text-[13px] font-semibold transition-colors"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <Palette class="size-4 shrink-0 text-(--accent-color)" />
          {{ $t("pet.petTab.accentTitle") }}
        </h3>
        <p
          class="text-xs leading-snug transition-colors"
          :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
        >
          {{ $t("pet.petTab.accentDesc") }}
        </p>

        <div class="mt-2.5 flex flex-wrap items-center gap-2">
          <button
            type="button"
            @click="emit('updateAccentColor', '')"
            :aria-pressed="!accentColor"
            class="flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[12px] font-medium transition-all duration-200"
            :class="[
              !accentColor
                ? 'border-(--accent-color) bg-(--accent-color) text-(--accent-on) shadow-sm'
                : isDarkMode
                  ? 'border-sky-400/25 bg-slate-900/30 text-slate-300 hover:border-sky-400 hover:text-sky-300'
                  : 'border-sky-200/80 bg-white/50 text-slate-600 hover:border-sky-300 hover:bg-white/80',
            ]"
          >
            <span
              class="size-2.5 rounded-full ring-1"
              :class="isDarkMode ? 'ring-white/40' : 'ring-black/15'"
              :style="{ backgroundColor: mainAccentColor }"
            ></span>
            {{ $t("pet.petTab.accentFollow") }}
          </button>

          <button
            v-for="preset in ACCENT_PRESETS"
            :key="preset.id"
            type="button"
            class="size-6 rounded-full outline-2 outline-offset-2 transition hover:scale-110"
            :style="{ backgroundColor: preset.color }"
            :class="
              isAccentActive(preset.color)
                ? isDarkMode
                  ? 'outline-white/85'
                  : 'outline-slate-700/70'
                : 'outline-transparent'
            "
            :aria-label="$t(`settings.text.accent.presets.${preset.id}`)"
            :aria-pressed="isAccentActive(preset.color)"
            :title="$t(`settings.text.accent.presets.${preset.id}`)"
            @click="emit('updateAccentColor', preset.color)"
          />

          <label
            class="relative grid size-6 cursor-pointer place-items-center rounded-full outline-2 outline-offset-2 transition hover:scale-110"
            :class="[
              isCustomAccent
                ? isDarkMode
                  ? 'outline-white/85'
                  : 'outline-slate-700/70'
                : isDarkMode
                  ? 'border border-dashed border-slate-500 text-slate-400 outline-transparent'
                  : 'border border-dashed border-slate-300 text-slate-400 outline-transparent',
            ]"
            :style="isCustomAccent ? { backgroundColor: accentColor } : undefined"
            :title="$t('pet.petTab.accentCustom')"
          >
            <Pipette v-if="!isCustomAccent" :size="13" />
            <input
              type="color"
              class="absolute inset-0 cursor-pointer opacity-0"
              :value="accentColor || mainAccentColor"
              :aria-label="$t('pet.petTab.accentCustom')"
              @input="emit('updateAccentColor', ($event.target as HTMLInputElement).value)"
            />
          </label>
        </div>

        <div
          class="mt-3 border-t pt-3 transition-colors"
          :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
        >
          <div class="flex items-baseline justify-between gap-3">
            <div class="min-w-0">
              <h4
                class="mb-0.5 flex items-center gap-1.5 text-[13px] font-semibold transition-colors"
                :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
              >
                <Droplet class="size-4 shrink-0 text-(--accent-color)" />
                {{ $t("pet.petTab.panelAlphaTitle") }}
              </h4>
              <p
                class="text-xs leading-snug"
                :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
              >
                {{ $t("pet.petTab.panelAlphaDesc") }}
              </p>
            </div>
            <div
              class="shrink-0 text-[20px] leading-none font-bold tracking-tight text-(--accent-color) tabular-nums"
            >
              {{ panelAlphaPercent }}%
            </div>
          </div>

          <div class="mt-4 mb-1.5">
            <input
              type="range"
              min="25"
              max="100"
              step="1"
              :value="panelAlphaPercent"
              @input="onPanelAlphaInput"
              class="custom-slider"
            />
            <div
              class="mt-1.5 flex justify-between text-[10px] font-bold tracking-wider transition-colors"
              :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
            >
              <span>MIN 25%</span>
              <span
                class="relative pl-2 text-(--accent-color) before:absolute before:top-[5px] before:left-0 before:size-1 before:rounded-full before:bg-(--accent-color) before:content-['']"
                >DEF 84%</span
              >
              <span>MAX 100%</span>
            </div>
          </div>

          <div class="mt-2.5 flex justify-end">
            <button
              type="button"
              @click="$emit('resetPanelAlpha')"
              class="reset-ghost"
              :class="
                isDarkMode
                  ? 'hover:border-sky-400 hover:text-sky-300'
                  : 'hover:border-sky-300 hover:text-sky-600'
              "
            >
              <RotateCcw class="size-3.5" />
              {{ $t("pet.petTab.panelAlphaReset") }}
            </button>
          </div>
        </div>
      </div>
    </div>

    <div
      class="rounded-xl border p-3.5 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <div>
        <div class="flex items-baseline justify-between gap-3">
          <h3
            class="flex items-center gap-1.5 text-[13px] font-semibold transition-colors"
            :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
          >
            <Ruler class="size-4 shrink-0 text-(--accent-color)" />
            {{ $t("pet.petTab.scaleTitle") }}
          </h3>
          <div
            class="shrink-0 text-[20px] leading-none font-bold tracking-tight text-(--accent-color) tabular-nums"
          >
            {{ percentLabel }}
          </div>
        </div>

        <div class="mt-5 mb-1.5">
          <input
            type="range"
            :min="PET_SCALE_MIN"
            :max="PET_SCALE_MAX"
            :step="0.01"
            :value="petScale"
            @input="onScaleInput"
            class="custom-slider"
          />
          <div
            class="mt-1.5 flex justify-between text-[10px] font-bold tracking-wider transition-colors"
            :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
          >
            <span>MIN {{ PET_SCALE_MIN * 100 }}%</span>
            <span
              class="relative pl-2 text-(--accent-color) before:absolute before:top-[5px] before:left-0 before:size-1 before:rounded-full before:bg-(--accent-color) before:content-['']"
              >DEF 100%</span
            >
            <span>MAX {{ PET_SCALE_MAX * 100 }}%</span>
          </div>
        </div>

        <div
          class="mt-2.5 flex justify-end border-t pt-2.5 transition-colors"
          :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
        >
          <button
            type="button"
            @click="$emit('resetScale')"
            class="reset-ghost"
            :class="
              isDarkMode
                ? 'hover:border-sky-400 hover:text-sky-300'
                : 'hover:border-sky-300 hover:text-sky-600'
            "
          >
            <RotateCcw class="size-3.5" />
            {{ $t("pet.petTab.scaleReset") }}
          </button>
        </div>
      </div>
    </div>

    <div
      class="rounded-xl border p-3.5 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <div>
        <h3
          class="mb-0.5 flex items-center gap-1.5 text-[13px] font-semibold transition-colors"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <Gauge class="size-4 shrink-0 text-(--accent-color)" />
          {{ $t("pet.petTab.live2dFpsTitle") }}
        </h3>
        <p
          class="text-xs leading-snug transition-colors"
          :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
        >
          {{ $t("pet.petTab.live2dFpsDesc") }}
        </p>

        <div class="mt-2.5 flex flex-wrap items-center gap-2">
          <button
            v-for="opt in fpsPresets"
            :key="opt.value"
            type="button"
            @click="emit('updateLive2dFps', opt.value)"
            class="chip"
            :class="live2dFps === opt.value ? 'chip-on' : 'chip-off'"
            :aria-pressed="live2dFps === opt.value"
          >
            {{ opt.label }}
          </button>

          <!-- 自定义帧率输入：0/留空 = 不限帧 -->
          <div class="flex items-center gap-1.5">
            <input
              type="number"
              min="10"
              max="144"
              step="1"
              :value="customFpsInput"
              :placeholder="t('pet.petTab.live2dFpsCustom')"
              @change="onCustomFpsChange"
              class="w-[76px] rounded-lg border px-2.5 py-1.5 text-[12px] font-medium transition-colors outline-none"
              :class="[
                isCustomFpsActive
                  ? 'border-(--accent-color) text-(--accent-color)'
                  : isDarkMode
                    ? 'border-sky-400/25 bg-slate-900/30 text-slate-300'
                    : 'border-sky-200/80 bg-white/50 text-slate-600',
              ]"
            />
            <span
              class="text-[10px] font-bold tracking-wider"
              :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
            >
              FPS
            </span>
          </div>
        </div>

        <div
          class="mt-2.5 flex justify-end border-t pt-2.5 transition-colors"
          :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
        >
          <button
            type="button"
            @click="$emit('resetLive2dFps')"
            class="reset-ghost"
            :class="
              isDarkMode
                ? 'hover:border-sky-400 hover:text-sky-300'
                : 'hover:border-sky-300 hover:text-sky-600'
            "
          >
            <RotateCcw class="size-3.5" />
            {{ $t("pet.petTab.live2dFpsReset") }}
          </button>
        </div>
      </div>
    </div>

    <div
      class="flex items-center justify-between gap-4 rounded-xl border p-3.5 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <div class="min-w-0">
        <h3
          class="mb-0.5 flex items-center gap-1.5 text-[13px] font-semibold"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <MousePointerClick class="size-4 shrink-0 text-(--accent-color)" />
          {{ $t("pet.petTab.clickJellyTitle") }}
        </h3>
        <p
          class="text-xs leading-snug transition-colors"
          :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
        >
          {{ $t("pet.petTab.clickJellyDesc") }}
        </p>
      </div>

      <button
        type="button"
        role="switch"
        :aria-checked="live2dClickJelly"
        @click="emit('updateLive2dClickJelly', !live2dClickJelly)"
        class="relative h-5 w-9 shrink-0 rounded-full border transition-colors duration-200"
        :class="
          live2dClickJelly
            ? 'border-(--accent-color) bg-(--accent-color)'
            : isDarkMode
              ? 'border-sky-400/25 bg-slate-700/60'
              : 'border-sky-200 bg-sky-100/70'
        "
      >
        <span
          class="absolute top-[3px] left-[3px] size-3.5 rounded-full bg-white shadow transition-transform duration-200"
          :class="live2dClickJelly ? 'translate-x-4' : 'translate-x-0'"
        />
      </button>
    </div>

    <div
      class="rounded-xl border p-3.5 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <div>
        <h3
          class="mb-2 flex items-center gap-1.5 text-[13px] font-semibold transition-colors"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <Sparkles class="size-4 shrink-0 text-(--accent-color)" />
          {{ $t("pet.petTab.particleTitle") }}
        </h3>

        <div class="flex flex-wrap gap-2">
          <button
            v-for="opt in particleOptions"
            :key="opt.value"
            @click="selectParticle(opt.value)"
            class="chip flex flex-1 items-center justify-center gap-1.5"
            :class="currentParticle === opt.value ? 'chip-on' : 'chip-off'"
            :aria-pressed="currentParticle === opt.value"
          >
            <component :is="opt.icon" class="size-3.5" v-if="opt.icon" />
            {{ opt.label }}
          </button>
        </div>
      </div>
    </div>

    <div
      class="rounded-xl border p-3.5 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <div>
        <div class="flex items-baseline justify-between gap-3">
          <h3
            class="flex items-center gap-1.5 text-[13px] font-semibold transition-colors"
            :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
          >
            <Volume2 class="size-4 shrink-0 text-(--accent-color)" />
            {{ $t("pet.petTab.volumeTitle") }}
          </h3>
          <div
            class="shrink-0 text-[20px] leading-none font-bold tracking-tight text-(--accent-color) tabular-nums"
          >
            {{ volumeLabel }}
          </div>
        </div>

        <div class="mt-5 mb-1.5">
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            :value="petVolume"
            @input="onVolumeInput"
            class="custom-slider"
          />
          <div
            class="mt-1.5 flex justify-between text-[10px] font-bold tracking-wider transition-colors"
            :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
          >
            <span>MIN 0%</span>
            <span
              class="relative pl-2 text-(--accent-color) before:absolute before:top-[5px] before:left-0 before:size-1 before:rounded-full before:bg-(--accent-color) before:content-['']"
              >DEF 50%</span
            >
            <span>MAX 100%</span>
          </div>
        </div>

        <div
          class="mt-2.5 flex justify-end border-t pt-2.5 transition-colors"
          :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
        >
          <button
            type="button"
            @click="$emit('resetVolume')"
            class="reset-ghost"
            :class="
              isDarkMode
                ? 'hover:border-sky-400 hover:text-sky-300'
                : 'hover:border-sky-300 hover:text-sky-600'
            "
          >
            <RotateCcw class="size-3.5" />
            {{ $t("pet.petTab.volumeReset") }}
          </button>
        </div>
      </div>
    </div>
  </article>
</template>

<script setup lang="ts">
import { computed, type Component } from "vue";
import { useI18n } from "vue-i18n";
import {
  Ruler,
  RotateCcw,
  Sparkles,
  Ban,
  Stars,
  Sun,
  Volume2,
  Gauge,
  MousePointerClick,
  Palette,
  Pipette,
  Droplet,
} from "@lucide/vue";
import { useUIStore } from "../../../../stores/modules/ui/ui";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PARTICLE_EFFECTS } from "@/components/game/standard/particles";
import { selectBackgroundEffect } from "@/api/services/scene";
import { ACCENT_PRESETS } from "@/composables/app/useAccentColor";

const props = defineProps<{
  isDarkMode: boolean;
  petScale: number;
  petVolume: number;
  PET_SCALE_MIN: number;
  PET_SCALE_MAX: number;
  /** Live2D 渲染帧率上限（0 = 不限制） */
  live2dFps: number;
  /** Live2D 待机点击是否播放果冻回弹 */
  live2dClickJelly: boolean;
  /** 桌宠主题色，空串 = 跟随主界面 */
  accentColor: string;
  /** 主界面当前生效的主题色，供「跟随主界面」预览 */
  mainAccentColor: string;
  /** 桌宠背景浓度（0.25-1） */
  panelAlpha: number;
}>();

const emit = defineEmits<{
  updateScale: [value: number];
  resetScale: [];
  updateVolume: [value: number];
  resetVolume: [];
  updateLive2dFps: [value: number];
  resetLive2dFps: [];
  updateLive2dClickJelly: [value: boolean];
  updateAccentColor: [value: string];
  updatePanelAlpha: [value: number];
  resetPanelAlpha: [];
}>();

const uiStore = useUIStore();
const { t } = useI18n();

const currentAccent = computed(() => props.accentColor.toLowerCase());
const isCustomAccent = computed(
  () => !!currentAccent.value && !ACCENT_PRESETS.some((p) => p.color === currentAccent.value),
);
const isAccentActive = (color: string) => currentAccent.value === color.toLowerCase();

const PANEL_ALPHA_MIN = 25;
const panelAlphaPercent = computed(() =>
  Math.round(Math.min(1, Math.max(PANEL_ALPHA_MIN / 100, props.panelAlpha)) * 100),
);

const onPanelAlphaInput = (event: Event) => {
  const target = event.target as HTMLInputElement;
  emit("updatePanelAlpha", Number(target.value) / 100);
};

const currentParticle = computed(() => uiStore.currentBackgroundEffect);

// 桌宠自己的词条（措辞与主设置页不同，如「无」vs「无特效」）；
// 注册表新增 petSupported 粒子却忘补词条时，回落到主设置页词条而不是露出 key
const PET_PARTICLE_LABELS: Record<string, string> = {
  StarField: "pet.petTab.particleStarField",
  BA: "pet.petTab.particleBA",
};
const PET_PARTICLE_ICONS: Record<string, Component> = {
  StarField: Stars,
  BA: Sun,
};

// 选项来自粒子注册表（只取 petSupported），与主设置页共用同一份真相
const particleOptions = computed(() => [
  { label: t("pet.petTab.particleNone"), value: "None", icon: Ban },
  ...PARTICLE_EFFECTS.filter((p) => p.petSupported).map((p) => ({
    label: t(PET_PARTICLE_LABELS[p.key] ?? `settings.background.particle.${p.i18n}`),
    value: p.key,
    icon: PET_PARTICLE_ICONS[p.key] ?? Sparkles,
  })),
]);

const selectParticle = async (value: string) => {
  uiStore.setBackgroundEffect(value);
  const appWindow = getCurrentWindow();
  await appWindow.emit("background-effect-changed", { effect: value });
  // 通知后端同步特效状态（失败仅记录，本地显示不受影响）
  selectBackgroundEffect(value).catch((e) => console.warn("selectBackgroundEffect 失败:", e));
};

const percentLabel = computed(() => {
  return `${Math.round(props.petScale * 100)}%`;
});

const volumeLabel = computed(() => {
  return `${Math.round(props.petVolume)}%`;
});

const onScaleInput = (event: Event) => {
  const target = event.target as HTMLInputElement;
  emit("updateScale", Number(target.value));
};

const onVolumeInput = (event: Event) => {
  const target = event.target as HTMLInputElement;
  emit("updateVolume", Number(target.value));
};

// ===== Live2D 帧率 =====
const FPS_PRESETS = [30, 60] as const;

const fpsPresets = computed(() => [
  ...FPS_PRESETS.map((fps) => ({ label: `${fps} FPS`, value: fps })),
  { label: t("pet.petTab.live2dFpsUnlimited"), value: 0 },
]);

// 预设之外的值（含 0 视为"不限"预设）在输入框中回显
const isCustomFpsActive = computed(
  () => props.live2dFps !== 30 && props.live2dFps !== 60 && props.live2dFps !== 0,
);
const customFpsInput = computed(() => (isCustomFpsActive.value ? props.live2dFps : ""));

const onCustomFpsChange = (event: Event) => {
  const target = event.target as HTMLInputElement;
  const raw = Number(target.value);
  if (Number.isNaN(raw)) return;
  // 夹紧到 10-144；0/负数视为不限帧
  const fps = raw <= 0 ? 0 : Math.min(144, Math.max(10, Math.round(raw)));
  emit("updateLive2dFps", fps);
};
</script>

<style scoped>
@reference "tailwindcss";

/* 选项胶囊与次级操作按钮：深浅两套主题在此收敛，模板里只留状态类 */
.chip {
  @apply rounded-lg border px-3 py-1.5 text-[12px] font-medium transition-all duration-200;
}

.chip-on {
  @apply border-(--accent-color) bg-(--accent-color) text-(--accent-on) shadow-sm;
}

.chip-off {
  @apply border-sky-200/80 bg-white/50 text-slate-600 hover:border-sky-300 hover:bg-white/80;
}

.dark .chip-off {
  @apply border-sky-400/25 bg-slate-900/30 text-slate-300 hover:border-sky-400 hover:text-sky-300;
}

.reset-ghost {
  @apply flex items-center gap-1.5 rounded-lg border border-sky-200/80 px-2.5 py-1 text-[12px] font-semibold text-slate-500 transition-colors active:scale-95;
}

.dark .reset-ghost {
  @apply border-sky-400/25 text-slate-400;
}

/* 自定义滑块轨道与手柄 (BA 科技感风格) */
.custom-slider {
  -webkit-appearance: none;
  appearance: none;
  width: 100%;
  background: transparent;
  outline: none;
}

.custom-slider::-webkit-slider-runnable-track {
  width: 100%;
  height: 5px;
  cursor: pointer;
  background-color: color-mix(in srgb, var(--accent-color) 32%, transparent);
  border-radius: 9999px;
  transition: background-color 0.2s;
}

.dark .custom-slider::-webkit-slider-runnable-track {
  background-color: rgba(51, 65, 85, 0.7);
}

.custom-slider:hover::-webkit-slider-runnable-track {
  background-color: color-mix(in srgb, var(--accent-color) 45%, transparent);
}

.dark .custom-slider:hover::-webkit-slider-runnable-track {
  background-color: rgba(71, 85, 105, 0.85);
}

.custom-slider::-webkit-slider-thumb {
  -webkit-appearance: none;
  appearance: none;
  height: 16px;
  width: 10px;
  border-radius: 3px;
  background-color: #ffffff;
  border: 2px solid var(--accent-color);
  cursor: pointer;
  margin-top: -5.5px;
  box-shadow: 0 1px 4px color-mix(in srgb, var(--accent-color) 40%, transparent);
  transition:
    transform 0.1s ease,
    box-shadow 0.1s ease,
    background-color 0.3s ease;
}

.dark .custom-slider::-webkit-slider-thumb {
  background-color: #0f172a; /* slate-900 */
  border: 2px solid var(--accent-color);
  box-shadow: 0 1px 4px color-mix(in srgb, var(--accent-color) 40%, transparent);
}

.custom-slider::-webkit-slider-thumb:active {
  transform: scale(0.85);
  box-shadow: 0 1px 3px color-mix(in srgb, var(--accent-color) 50%, transparent);
  border-color: var(--accent-color);
}

.dark .custom-slider::-webkit-slider-thumb:active {
  border-color: var(--accent-color);
}
</style>
