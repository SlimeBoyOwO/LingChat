<template>
  <article class="flex w-full flex-1 flex-col">
    <header
      class="mb-6 flex items-end justify-between border-b-2 pb-2 transition-colors"
      :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
    >
      <div>
        <h2
          class="mb-1 flex items-center gap-2 text-xl font-black tracking-wide transition-colors"
          :class="isDarkMode ? 'text-slate-100' : 'text-slate-800'"
        >
          {{ $t("pet.petTab.title") }}
        </h2>
        <p
          class="text-xs font-medium transition-colors"
          :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
        >
          {{ $t("pet.petTab.desc") }}
        </p>
      </div>
      <span
        class="font-mono text-4xl font-bold italic transition-colors select-none"
        :class="isDarkMode ? 'text-slate-600' : 'text-sky-200/70'"
        >01</span
      >
    </header>

    <div class="mt-4 grid grid-cols-1 gap-4">
      <div
        @click="selectMode('normal')"
        class="relative flex min-h-28 cursor-pointer flex-col overflow-hidden rounded-xl border p-4 shadow-sm transition-all duration-300 hover:-translate-y-1"
        :class="[
          isDarkMode
            ? 'border-sky-400/20 hover:border-sky-500 hover:bg-slate-800/60'
            : 'border-sky-200/70 hover:border-sky-400 hover:bg-white/80',
          currentMode === 'normal'
            ? isDarkMode
              ? 'bg-slate-900/50 ring-2 ring-sky-500'
              : 'bg-sky-100/70 ring-2 ring-sky-400'
            : isDarkMode
              ? 'bg-slate-900/40'
              : 'bg-white/55',
        ]"
      >
        <div class="mb-2 flex items-center gap-3">
          <div
            :class="[
              'rounded-lg p-2 transition-colors',
              currentMode === 'normal' || !isDarkMode
                ? 'bg-sky-100/10 text-sky-500'
                : 'bg-slate-800 text-slate-400',
            ]"
          >
            <MessageSquare class="h-5 w-5" />
          </div>
          <h3 class="text-lg font-bold" :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'">
            {{ $t("pet.petTab.modeNormal") }}
          </h3>
        </div>
        <p class="text-xs" :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'">
          {{ $t("pet.petTab.modeNormalDesc") }}
        </p>
      </div>

      <div
        @click="selectMode('game')"
        class="relative flex min-h-28 cursor-pointer flex-col overflow-hidden rounded-xl border p-4 shadow-sm transition-all duration-300 hover:-translate-y-1"
        :class="[
          isDarkMode
            ? 'border-sky-400/20 hover:border-violet-500 hover:bg-slate-800/60'
            : 'border-sky-200/70 hover:border-violet-400 hover:bg-white/80',
          currentMode === 'game'
            ? isDarkMode
              ? 'bg-slate-900/50 ring-2 ring-violet-500'
              : 'bg-violet-100/60 ring-2 ring-violet-400'
            : isDarkMode
              ? 'bg-slate-900/40'
              : 'bg-white/55',
        ]"
      >
        <div class="mb-2 flex items-center gap-3">
          <div
            :class="[
              'rounded-lg p-2 transition-colors',
              currentMode === 'game' || !isDarkMode
                ? 'bg-violet-100/10 text-violet-500'
                : 'bg-slate-800 text-slate-400',
            ]"
          >
            <Gamepad2 class="h-5 w-5" />
          </div>
          <h3 class="text-lg font-bold" :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'">
            {{ $t("pet.petTab.modeGame") }}
          </h3>
        </div>
        <p class="text-xs" :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'">
          {{ $t("pet.petTab.modeGameDesc") }}
        </p>
      </div>
    </div>

    <div
      class="group relative mt-4 overflow-hidden rounded-xl border p-4 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <Ruler
        class="absolute -right-4 -bottom-4 h-32 w-32 -rotate-12 opacity-50 transition-all duration-300 group-hover:scale-110"
        :class="isDarkMode ? 'text-slate-700' : 'text-slate-50'"
      />

      <div class="relative z-10">
        <h3
          class="mb-4 flex items-center gap-2 text-lg font-bold"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <Volume2 class="h-5 w-5 text-sky-500" />
          {{ $t("pet.petTab.scaleTitle") }}
        </h3>
        <div class="mb-6 flex items-end gap-3">
          <div class="text-4xl font-bold tracking-tighter text-sky-500">
            {{ percentLabel }}
          </div>
          <div
            class="mb-1.5 rounded px-2 py-0.5 font-mono text-[10px] font-bold uppercase transition-colors"
            :class="isDarkMode ? 'bg-slate-700/60 text-slate-300' : 'bg-sky-100/70 text-sky-700'"
          >
            CURRENT SCALE
          </div>
        </div>

        <div class="relative mt-8 mb-6">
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
            class="mt-4 flex justify-between font-mono text-[11px] font-bold transition-colors"
            :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
          >
            <span>MIN {{ PET_SCALE_MIN * 100 }}%</span>
            <span
              class="relative pl-2 text-sky-500 before:absolute before:top-1.5 before:left-0 before:h-1 before:w-1 before:rounded-full before:bg-sky-400 before:content-['']"
              >DEF 100%</span
            >
            <span>MAX {{ PET_SCALE_MAX * 100 }}%</span>
          </div>
        </div>

        <div
          class="mt-6 flex justify-end border-t pt-4 transition-colors"
          :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
        >
          <button
            type="button"
            @click="$emit('resetScale')"
            class="flex items-center gap-2 rounded-lg bg-sky-500 px-5 py-2 text-[13px] font-bold text-white shadow-[0_4px_12px_rgba(56,189,248,0.25)] transition-all hover:bg-sky-400 hover:shadow-[0_6px_16px_rgba(56,189,248,0.35)] active:scale-95"
          >
            <RotateCcw class="h-4 w-4" />
            {{ $t("pet.petTab.scaleReset") }}
          </button>
        </div>
      </div>
    </div>

    <div
      class="group relative mt-4 overflow-hidden rounded-xl border p-4 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <Gauge
        class="absolute -right-4 -bottom-4 h-32 w-32 -rotate-12 opacity-10 transition-all duration-300 group-hover:scale-110"
        :class="isDarkMode ? 'text-slate-700' : 'text-slate-300'"
      />

      <div class="relative z-10">
        <h3
          class="mb-1 flex items-center gap-2 text-lg font-bold"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <Gauge class="h-5 w-5 text-sky-500" />
          {{ $t("pet.petTab.live2dFpsTitle") }}
        </h3>
        <p class="mb-4 text-xs" :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'">
          {{ $t("pet.petTab.live2dFpsDesc") }}
        </p>

        <div class="flex flex-wrap items-center gap-3">
          <button
            v-for="opt in fpsPresets"
            :key="opt.value"
            type="button"
            @click="emit('updateLive2dFps', opt.value)"
            class="rounded-lg border px-4 py-2 text-sm font-medium transition-all duration-200"
            :class="[
              live2dFps === opt.value
                ? 'border-sky-500 bg-sky-500 text-white shadow-md'
                : isDarkMode
                  ? 'border-sky-400/25 bg-slate-900/30 text-slate-300 hover:border-sky-400 hover:text-sky-300'
                  : 'border-sky-200/80 bg-white/50 text-slate-600 hover:border-sky-300 hover:bg-white/80',
            ]"
          >
            {{ opt.label }}
          </button>

          <!-- 自定义帧率输入：0/留空 = 不限帧 -->
          <div class="flex items-center gap-2">
            <input
              type="number"
              min="10"
              max="144"
              step="1"
              :value="customFpsInput"
              :placeholder="t('pet.petTab.live2dFpsCustom')"
              @change="onCustomFpsChange"
              class="w-24 rounded-lg border px-3 py-2 text-sm font-medium transition-colors outline-none"
              :class="[
                isCustomFpsActive
                  ? 'border-sky-500 text-sky-500'
                  : isDarkMode
                    ? 'border-sky-400/25 bg-slate-900/30 text-slate-300'
                    : 'border-sky-200/80 bg-white/50 text-slate-600',
              ]"
            />
            <span class="text-xs" :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'">
              FPS
            </span>
          </div>
        </div>

        <div
          class="mt-6 flex justify-end border-t pt-4 transition-colors"
          :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
        >
          <button
            type="button"
            @click="$emit('resetLive2dFps')"
            class="flex items-center gap-2 rounded-lg bg-sky-500 px-5 py-2 text-[13px] font-bold text-white shadow-[0_4px_12px_rgba(56,189,248,0.25)] transition-all hover:bg-sky-400 hover:shadow-[0_6px_16px_rgba(56,189,248,0.35)] active:scale-95"
          >
            <RotateCcw class="h-4 w-4" />
            {{ $t("pet.petTab.live2dFpsReset") }}
          </button>
        </div>
      </div>
    </div>

    <div
      class="group relative mt-4 overflow-hidden rounded-xl border p-4 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <MousePointerClick
        class="absolute -right-4 -bottom-4 h-32 w-32 -rotate-12 opacity-10 transition-all duration-300 group-hover:scale-110"
        :class="isDarkMode ? 'text-slate-700' : 'text-slate-300'"
      />

      <div class="relative z-10 flex items-center justify-between gap-4">
        <div>
          <h3
            class="mb-1 flex items-center gap-2 text-lg font-bold"
            :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
          >
            <MousePointerClick class="h-5 w-5 text-sky-500" />
            {{ $t("pet.petTab.clickJellyTitle") }}
          </h3>
          <p class="text-xs" :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'">
            {{ $t("pet.petTab.clickJellyDesc") }}
          </p>
        </div>

        <button
          type="button"
          role="switch"
          :aria-checked="live2dClickJelly"
          @click="emit('updateLive2dClickJelly', !live2dClickJelly)"
          class="relative h-6 w-11 shrink-0 rounded-full border transition-colors duration-200"
          :class="
            live2dClickJelly
              ? 'border-sky-500 bg-sky-500'
              : isDarkMode
                ? 'border-sky-400/25 bg-slate-700/60'
                : 'border-sky-200 bg-sky-100/70'
          "
        >
          <span
            class="absolute top-1 left-1 h-4 w-4 rounded-full bg-white shadow transition-transform duration-200"
            :class="live2dClickJelly ? 'translate-x-5' : 'translate-x-0'"
          />
        </button>
      </div>
    </div>

    <div
      class="group relative mt-4 overflow-hidden rounded-xl border p-4 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <Sparkles
        class="absolute -right-4 -bottom-4 h-32 w-32 -rotate-12 opacity-10 transition-all duration-300 group-hover:scale-110"
        :class="isDarkMode ? 'text-slate-700' : 'text-slate-300'"
      />

      <div class="relative z-10">
        <h3
          class="mb-4 flex items-center gap-2 text-lg font-bold"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <Sparkles class="h-5 w-5 text-sky-500" />
          {{ $t("pet.petTab.particleTitle") }}
        </h3>

        <div class="flex flex-wrap gap-3">
          <button
            v-for="opt in particleOptions"
            :key="opt.value"
            @click="selectParticle(opt.value)"
            class="flex flex-1 items-center justify-center gap-2 rounded-lg border px-4 py-2 text-sm font-medium transition-all duration-200"
            :class="[
              currentParticle === opt.value
                ? 'border-sky-500 bg-sky-500 text-white shadow-md'
                : isDarkMode
                  ? 'border-sky-400/25 bg-slate-900/30 text-slate-300 hover:border-sky-400 hover:text-sky-300'
                  : 'border-sky-200/80 bg-white/50 text-slate-600 hover:border-sky-300 hover:bg-white/80',
            ]"
          >
            <component :is="opt.icon" class="h-4 w-4" v-if="opt.icon" />
            {{ opt.label }}
          </button>
        </div>
      </div>
    </div>

    <div
      class="group relative mt-4 overflow-hidden rounded-xl border p-4 shadow-sm backdrop-blur-sm transition-colors duration-300"
      :class="isDarkMode ? 'border-sky-400/20 bg-slate-900/40' : 'border-sky-200/70 bg-white/55'"
    >
      <Volume2
        class="absolute -right-4 -bottom-4 h-32 w-32 -rotate-12 opacity-10 transition-all duration-300 group-hover:scale-110"
        :class="isDarkMode ? 'text-slate-700' : 'text-slate-200'"
      />

      <div class="relative z-10">
        <h3
          class="mb-4 flex items-center gap-2 text-lg font-bold"
          :class="isDarkMode ? 'text-slate-200' : 'text-slate-800'"
        >
          <Volume2 class="h-5 w-5 text-sky-500" />
          {{ $t("pet.petTab.volumeTitle") }}
        </h3>
        <div class="mb-6 flex items-end gap-3">
          <div class="text-4xl font-bold tracking-tighter text-sky-500">
            {{ volumeLabel }}
          </div>
          <div
            class="mb-1.5 rounded px-2 py-0.5 font-mono text-[10px] font-bold uppercase transition-colors"
            :class="isDarkMode ? 'bg-slate-700/60 text-slate-300' : 'bg-sky-100/70 text-sky-700'"
          >
            PET VOLUME
          </div>
        </div>

        <div class="relative mt-8 mb-6">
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
            class="mt-4 flex justify-between font-mono text-[11px] font-bold transition-colors"
            :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
          >
            <span>MIN 0%</span>
            <span
              class="relative pl-2 text-sky-500 before:absolute before:top-1.5 before:left-0 before:h-1 before:w-1 before:rounded-full before:bg-sky-400 before:content-['']"
              >DEF 50%</span
            >
            <span>MAX 100%</span>
          </div>
        </div>

        <div
          class="mt-6 flex justify-end border-t pt-4 transition-colors"
          :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
        >
          <button
            type="button"
            @click="$emit('resetVolume')"
            class="flex items-center gap-2 rounded-lg bg-sky-500 px-5 py-2 text-[13px] font-bold text-white shadow-[0_4px_12px_rgba(56,189,248,0.25)] transition-all hover:bg-sky-400 hover:shadow-[0_6px_16px_rgba(56,189,248,0.35)] active:scale-95"
          >
            <RotateCcw class="h-4 w-4" />
            {{ $t("pet.petTab.volumeReset") }}
          </button>
        </div>
      </div>
    </div>
  </article>
</template>

<script setup lang="ts">
import { ref, computed, type Component } from "vue";
import { useI18n } from "vue-i18n";
import {
  Ruler,
  RotateCcw,
  MessageSquare,
  Gamepad2,
  Sparkles,
  Ban,
  Stars,
  Sun,
  Volume2,
  Gauge,
  MousePointerClick,
} from "@lucide/vue";
import { useUIStore } from "../../../../stores/modules/ui/ui";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PARTICLE_EFFECTS } from "@/components/game/standard/particles";
import { selectBackgroundEffect } from "@/api/services/scene";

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
}>();

const emit = defineEmits<{
  updateScale: [value: number];
  resetScale: [];
  updateVolume: [value: number];
  resetVolume: [];
  updateLive2dFps: [value: number];
  resetLive2dFps: [];
  updateLive2dClickJelly: [value: boolean];
}>();

const uiStore = useUIStore();
const { t } = useI18n();

const currentMode = ref("normal");
const selectMode = (mode: string) => {
  currentMode.value = mode;
  // 空函数，留作后续逻辑实现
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
  height: 6px;
  cursor: pointer;
  background-color: rgba(186, 230, 253, 0.65);
  border-radius: 9999px;
  transition: background-color 0.2s;
}

.dark .custom-slider::-webkit-slider-runnable-track {
  background-color: rgba(51, 65, 85, 0.7);
}

.custom-slider:hover::-webkit-slider-runnable-track {
  background-color: rgba(125, 211, 252, 0.75);
}

.dark .custom-slider:hover::-webkit-slider-runnable-track {
  background-color: rgba(71, 85, 105, 0.85);
}

.custom-slider::-webkit-slider-thumb {
  -webkit-appearance: none;
  appearance: none;
  height: 20px;
  width: 12px;
  border-radius: 4px;
  background-color: #ffffff;
  border: 3px solid #38bdf8; /* sky-400 */
  cursor: pointer;
  margin-top: -7px;
  box-shadow: 0 2px 6px rgba(56, 189, 248, 0.4);
  transition:
    transform 0.1s ease,
    box-shadow 0.1s ease,
    background-color 0.3s ease;
}

.dark .custom-slider::-webkit-slider-thumb {
  background-color: #0f172a; /* slate-900 */
  border: 3px solid #0ea5e9; /* sky-500 */
  box-shadow: 0 2px 6px rgba(14, 165, 233, 0.4);
}

.custom-slider::-webkit-slider-thumb:active {
  transform: scale(0.85);
  box-shadow: 0 1px 3px rgba(56, 189, 248, 0.5);
  border-color: #0ea5e9; /* sky-500 */
}

.dark .custom-slider::-webkit-slider-thumb:active {
  border-color: #38bdf8; /* sky-400 */
}
</style>
