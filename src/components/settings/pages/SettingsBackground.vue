<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit
      class="max-w-[1240px]"
      :pane="uiStore.isNarrowScreen ? (narrowView === 'menu' ? 'index' : 'main') : undefined"
      :title="$t(`settings.background.sections.${section}.title`)"
      :subtitle="$t(`settings.background.sections.${section}.desc`)"
    >
      <template #index>
        <h2 class="flex items-center gap-3 text-lg font-bold md:text-2xl">
          <MountainSnow :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
          {{ $t("nav.background") }}
        </h2>

        <nav
          class="mt-5 flex flex-col gap-0.5 border-t border-(--rule) pt-3"
          :aria-label="$t('nav.background')"
        >
          <button
            v-for="item in SECTIONS"
            :key="item.key"
            type="button"
            class="stage-nav-item"
            :aria-current="section === item.key ? 'page' : undefined"
            @click="openSection(item.key)"
          >
            <component :is="item.icon" :size="16" class="shrink-0" />
            <span class="truncate">{{ $t(`settings.background.sections.${item.key}.title`) }}</span>
          </button>
        </nav>
      </template>

      <template #lead>
        <button
          v-if="uiStore.isNarrowScreen"
          type="button"
          class="stage-icon-btn -ms-1"
          :aria-label="$t('common.back')"
          @click="narrowView = 'menu'"
        >
          <ChevronLeft :size="20" />
        </button>
      </template>

      <!-- 场景管理 -->
      <SceneManageSection v-if="section === 'scenes'" />

      <!-- 粒子与天气：两层互不覆盖，可同时开启 -->
      <div v-else-if="section === 'effects'" class="space-y-7">
        <GlassSection
          :title="$t('settings.background.particle.title')"
          :desc="$t('settings.background.particle.desc')"
          bare
        >
          <div class="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
            <button
              v-for="opt in particleOptions"
              :key="opt.value"
              type="button"
              class="stage-chip"
              :aria-pressed="currentParticle === opt.value"
              @click="updateParticle(opt.value)"
            >
              <component :is="opt.icon" :size="16" class="shrink-0" />
              <span class="truncate">{{ opt.label }}</span>
            </button>
          </div>
        </GlassSection>

        <GlassSection
          :title="$t('settings.background.weather.title')"
          :desc="$t('settings.background.weather.desc')"
          bare
        >
          <div class="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
            <button
              v-for="opt in weatherOptions"
              :key="opt.value"
              type="button"
              class="stage-chip"
              :aria-pressed="currentWeather === opt.value"
              @click="updateWeather(opt.value)"
            >
              <component :is="opt.icon" :size="16" class="shrink-0" />
              <span class="truncate">{{ opt.label }}</span>
            </button>
          </div>

          <!-- 自动同步现实天气：没填城市不能开启，清空城市自动关闭 -->
          <div class="stage-list mt-3">
            <GlassRow
              :title="$t('settings.background.weather.autoSync')"
              :desc="$t('settings.background.weather.autoSyncDesc')"
            >
              <div class="flex items-center gap-3">
                <input
                  v-model="weatherCityDraft"
                  class="stage-field w-40 py-2"
                  :aria-label="$t('settings.background.weather.city')"
                  :placeholder="$t('settings.background.weather.cityPlaceholder')"
                  @change="saveWeatherCity"
                />
                <Toggle
                  :key="syncEpoch"
                  :checked="weatherAutoSync"
                  :disabled="!weatherCityDraft.trim()"
                  @change="toggleWeatherSync"
                />
              </div>
            </GlassRow>
          </div>
        </GlassSection>
      </div>

      <!-- 额外选项 -->
      <div v-else class="space-y-7">
        <GlassSection :title="$t('settings.background.sections.extra.groupDisplay')">
          <GlassRow
            :title="$t('settings.background.animation.sceneAwareness')"
            :desc="$t('settings.background.animation.sceneAwarenessDesc')"
          >
            <Toggle
              :checked="settingsStore.sceneAwarenessEnabled"
              @change="settingsStore.setSceneAwarenessEnabled($event)"
            />
          </GlassRow>
          <!-- HDR 模式仅 Windows：WebView2 强制色彩配置在 HDR 下会发灰发暗 -->
          <GlassRow
            v-if="isWindows()"
            :title="$t('settings.background.hdr.enable')"
            :desc="$t('settings.background.hdr.restartHint')"
          >
            <div class="flex items-center gap-3">
              <button
                v-if="hdrChanged"
                type="button"
                class="stage-btn border-(--earned)/50 text-(--earned)"
                @click="restartApp(t('settings.background.hdr.restartConfirm'))"
              >
                <RotateCw :size="15" />
                {{ $t("settings.background.hdr.restartBtn") }}
              </button>
              <Toggle
                :checked="settingsStore.hdrModeEnabled"
                @change="settingsStore.setHdrModeEnabled($event)"
              />
            </div>
          </GlassRow>
          <!-- 强制独显仅 Windows：让 WebView2 的 GPU 进程优先选择独立显卡 -->
          <GlassRow
            v-if="isWindows()"
            :title="$t('settings.background.gpuPreference.enable')"
            :desc="$t('settings.background.gpuPreference.restartHint')"
          >
            <div class="flex items-center gap-3">
              <button
                v-if="gpuPreferenceChanged"
                type="button"
                class="stage-btn border-(--earned)/50 text-(--earned)"
                @click="restartApp(t('settings.background.gpuPreference.restartConfirm'))"
              >
                <RotateCw :size="15" />
                {{ $t("settings.background.hdr.restartBtn") }}
              </button>
              <Toggle
                :checked="settingsStore.forceHighPerformanceGpuEnabled"
                @change="settingsStore.setForceHighPerformanceGpuEnabled($event)"
              />
            </div>
          </GlassRow>
        </GlassSection>

        <GlassSection
          :title="$t('settings.background.perf.title')"
          :desc="$t('settings.background.perf.desc')"
        >
          <template #actions>
            <button
              type="button"
              class="stage-btn"
              :disabled="perfLoading"
              @click="handleRedetectPerf"
            >
              <LoaderCircle v-if="perfLoading" :size="15" class="animate-spin" />
              <RefreshCw v-else :size="15" />
              {{
                perfLoading
                  ? $t("settings.background.perf.detectingShort")
                  : $t("settings.background.perf.redetect")
              }}
            </button>
          </template>

          <p v-if="perfLoading && !cpuInfo" class="px-5 py-4 text-sm text-(--muted)">
            {{ $t("settings.background.perf.detecting") }}
          </p>
          <p v-else-if="perfError && !cpuInfo" class="px-5 py-4 text-sm text-red-300">
            {{ perfError }}
          </p>
          <template v-else-if="cpuInfo">
            <p
              v-for="msg in perfWarnings"
              :key="msg"
              class="flex items-start gap-2 px-5 py-3 text-xs leading-relaxed text-(--earned)"
            >
              <TriangleAlert :size="14" class="mt-px shrink-0" />
              {{ msg }}
            </p>
            <GlassRow v-for="row in perfRows" :key="row.label" :title="row.label" :desc="row.name">
              <span
                class="rounded-full px-2.5 py-0.5 text-xs font-bold"
                :class="tierBadgeClassFor(row.tier)"
                :style="{ backgroundColor: getPerfTierColor(row.tier) + '99' }"
              >
                {{ getTierLabel(row.tier) }}
              </span>
            </GlassRow>
            <GlassRow :title="$t('settings.background.perf.suggestedFps')">
              <span class="text-sm text-(--ink) tabular-nums">{{ suggestedFps }} FPS</span>
            </GlassRow>
          </template>
        </GlassSection>
      </div>
    </GlassSplit>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted, computed } from "vue";
import { useI18n } from "vue-i18n";
import { relaunch } from "@tauri-apps/plugin-process";
import {
  Ban,
  ChevronLeft,
  Images,
  LoaderCircle,
  MountainSnow,
  RefreshCw,
  RotateCw,
  SlidersHorizontal,
  Sparkles,
  TriangleAlert,
} from "@lucide/vue";
import { Toggle } from "../../base";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import GlassRow from "@/components/ui/GlassRow.vue";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { useDialogStore } from "../../../stores/modules/ui/dialog";
import { useSettingsStore } from "../../../stores/modules/settings";
import { isWindows } from "@/utils/platform";
import { PARTICLE_EFFECTS, WEATHER_EFFECTS } from "@/components/game/standard/particles";
import { particleIcon, weatherIcon } from "@/components/game/standard/particles/icons";
import {
  selectBackgroundEffect,
  selectWeatherEffect,
  getWeatherSyncConfig,
  setWeatherCity,
  setWeatherAutoSync,
} from "../../../api/services/scene";
import {
  getCpuInfo,
  redetectCpu,
  getTierLabel,
  getSuggestedMaxFps,
  getPerfTierColor,
  getCombinedTier,
  type CpuInfo,
  type PerfTier,
} from "../../../api/services/cpu-perf";
import {
  getGpuInfo,
  redetectGpu,
  getActiveGpu,
  type GpuInfo,
} from "../../../api/services/gpu-perf";
import SceneManageSection from "../background/SceneManageSection.vue";

const uiStore = useUIStore();
const settingsStore = useSettingsStore();
const dialogStore = useDialogStore();
const { t } = useI18n();

const SECTIONS = [
  { key: "scenes", icon: Images },
  { key: "effects", icon: Sparkles },
  { key: "extra", icon: SlidersHorizontal },
] as const;
type SectionKey = (typeof SECTIONS)[number]["key"];
const section = ref<SectionKey>("scenes");
/** 窄屏下目录与正文分屏显示 */
const narrowView = ref<"menu" | "main">("menu");

function openSection(key: SectionKey) {
  section.value = key;
  narrowView.value = "main";
}

// 粒子与天气选项读特效注册表，与桌宠设置页共用一份真相，新增特效无需改这里
const particleOptions = computed(() => [
  { label: t("settings.background.particle.none"), value: "None", icon: Ban },
  ...PARTICLE_EFFECTS.map((p) => ({
    label: t(`settings.background.particle.${p.i18n}`),
    value: p.key,
    icon: particleIcon(p.key),
  })),
]);
const weatherOptions = computed(() => [
  { label: t("settings.background.weather.none"), value: "None", icon: Ban },
  ...WEATHER_EFFECTS.map((p) => ({
    label: t(`settings.background.weather.${p.i18n}`),
    value: p.key,
    icon: weatherIcon(p.key),
  })),
]);

const currentParticle = computed(() => settingsStore.backgroundEffect);
const currentWeather = computed(() => settingsStore.weatherEffect);

// 进入设置页时的 HDR 与强制独显初始值；开关改变后才出现重启按钮，改回原值则隐藏
const initialHdrMode = ref(settingsStore.hdrModeEnabled);
const hdrChanged = computed(() => settingsStore.hdrModeEnabled !== initialHdrMode.value);
const initialGpuPreference = ref(settingsStore.forceHighPerformanceGpuEnabled);
const gpuPreferenceChanged = computed(
  () => settingsStore.forceHighPerformanceGpuEnabled !== initialGpuPreference.value,
);

async function restartApp(confirmMessage: string) {
  const ok = await dialogStore.confirm(confirmMessage);
  if (!ok) return;
  try {
    await relaunch();
  } catch (e) {
    console.error("重启失败:", e);
    dialogStore.alert(t("settings.background.hdr.restartFailed"));
  }
}

// ── 硬件性能检测（CPU + GPU） ──
const cpuInfo = ref<CpuInfo | null>(null);
const gpuInfo = ref<GpuInfo | null>(null);
const activeGpu = ref<GpuInfo | null>(null);
const perfLoading = ref(true);
const perfError = ref<string | null>(null);

function tierBadgeClassFor(tier: PerfTier): string {
  switch (tier) {
    case "Internet":
      return "bg-gray-500/60 text-gray-100";
    case "Low":
      return "bg-yellow-600/60 text-yellow-100";
    case "Medium":
      return "bg-blue-500/60 text-blue-100";
    case "High":
      return "bg-green-500/60 text-green-100";
    default:
      return "bg-white/20 text-white/60";
  }
}

/** 综合性能等级取最低；GPU 优先取当前调用的卡，回退最高性能的卡，分级不适用时仅按 CPU */
const combinedTier = computed<PerfTier | null>(() => {
  if (!cpuInfo.value) return null;
  const cpuTier = cpuInfo.value.tier as PerfTier;
  const activeTier =
    activeGpu.value?.is_applicable && activeGpu.value.name
      ? (activeGpu.value.tier as PerfTier)
      : null;
  const maxTier = gpuInfo.value?.is_applicable ? (gpuInfo.value.tier as PerfTier) : null;
  return getCombinedTier(cpuTier, activeTier ?? maxTier);
});

const suggestedFps = computed(() =>
  combinedTier.value ? getSuggestedMaxFps(combinedTier.value) : 30,
);

const perfWarnings = computed(() =>
  [cpuInfo.value?.is_unknown ? cpuInfo.value.unknown_message : "", gpuInfo.value?.message].filter(
    (m): m is string => !!m,
  ),
);

/** 性能检测各行：CPU、最高性能 GPU、当前调用 GPU、综合等级 */
const perfRows = computed(() => {
  const rows: { label: string; name?: string; tier: PerfTier }[] = [];
  if (!cpuInfo.value) return rows;
  rows.push({
    label: t("settings.background.perf.cpuName"),
    name: cpuInfo.value.brand,
    tier: cpuInfo.value.tier as PerfTier,
  });
  for (const [gpu, key] of [
    [gpuInfo.value, "gpuName"],
    [activeGpu.value, "activeGpuName"],
  ] as const) {
    if (gpu?.is_applicable && gpu.name) {
      rows.push({
        label: t(`settings.background.perf.${key}`),
        name: gpu.name,
        tier: gpu.tier as PerfTier,
      });
    }
  }
  if (combinedTier.value) {
    rows.push({ label: t("settings.background.perf.combinedTier"), tier: combinedTier.value });
  }
  return rows;
});

onMounted(async () => {
  await fetchPerfInfo();
  // 天气同步配置与高级设置配置树同键，各自挂载时读一次即保持一致
  try {
    const cfg = await getWeatherSyncConfig();
    weatherCityDraft.value = cfg.city;
    weatherAutoSync.value = cfg.auto_sync;
  } catch (e) {
    console.warn("getWeatherSyncConfig 失败:", e);
  }
});

async function fetchPerfInfo(): Promise<void> {
  perfLoading.value = true;
  perfError.value = null;
  try {
    // 当前调用 GPU 读取真实 WebGL 渲染器，失败不影响其余信息
    const [cpu, gpu, active] = await Promise.all([
      getCpuInfo(),
      getGpuInfo(),
      getActiveGpu().catch(() => null),
    ]);
    cpuInfo.value = cpu;
    gpuInfo.value = gpu;
    activeGpu.value = active;
  } catch (e: any) {
    perfError.value = e?.message || t("settings.background.perf.fetchFailed");
    console.error("获取硬件性能信息失败", e);
  } finally {
    perfLoading.value = false;
  }
}

async function handleRedetectPerf(): Promise<void> {
  perfLoading.value = true;
  perfError.value = null;
  try {
    const [cpu, gpu, active] = await Promise.all([
      redetectCpu(),
      redetectGpu(),
      getActiveGpu().catch(() => null),
    ]);
    cpuInfo.value = cpu;
    gpuInfo.value = gpu;
    activeGpu.value = active;
    uiStore.showSuccess({
      title: t("settings.background.perf.detectComplete"),
      message: t("settings.background.perf.tierMessage", {
        tier: combinedTier.value
          ? getTierLabel(combinedTier.value)
          : t("settings.background.perf.unknown"),
      }),
      duration: 3000,
    });
  } catch (e: any) {
    console.error("重新检测硬件性能失败", e);
    uiStore.showError({
      title: t("settings.background.perf.redetectFailed"),
      message: e?.message || "",
    });
  } finally {
    perfLoading.value = false;
  }
}

function updateParticle(value: string): void {
  uiStore.setBackgroundEffect(value);
  // 通知后端同步特效状态，失败仅记录
  selectBackgroundEffect(value).catch((e) => console.warn("selectBackgroundEffect 失败:", e));
}

// 天气层只写自己的槽位，不清氛围层
function updateWeather(value: string): void {
  uiStore.setWeatherEffect(value);
  // 后端据此判断下一轮对话是否需要天气旁白
  selectWeatherEffect(value).catch((e) => console.warn("selectWeatherEffect 失败:", e));
  // 手动选天气即关闭自动同步
  if (weatherAutoSync.value) {
    weatherAutoSync.value = false;
    setWeatherAutoSync(false).catch((e) => console.warn("setWeatherAutoSync 失败:", e));
  }
}

// ── 自动同步现实天气 ──
const weatherCityDraft = ref("");
const weatherAutoSync = ref(false);
/** 写入失败时重建开关，让其回到真实状态 */
const syncEpoch = ref(0);

async function saveWeatherCity(): Promise<void> {
  const city = weatherCityDraft.value.trim();
  try {
    await setWeatherCity(city);
    // 清空城市即失去同步资格，后端也会一并关闭
    if (!city) weatherAutoSync.value = false;
  } catch (e) {
    console.warn("setWeatherCity 失败:", e);
  }
}

async function toggleWeatherSync(next: boolean): Promise<void> {
  if (!weatherCityDraft.value.trim()) return;
  try {
    await setWeatherAutoSync(next);
    weatherAutoSync.value = next;
  } catch (e) {
    console.warn("setWeatherAutoSync 失败:", e);
    syncEpoch.value++;
  }
}
</script>
