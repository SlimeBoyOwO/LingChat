<template>
  <div class="space-y-7">
    <GlassSection :title="$t('settings.cast.control')">
      <!-- 总开关决定应用启动时是否自动开启投屏 -->
      <GlassRow :title="$t('settings.cast.enable')" :desc="$t('settings.cast.enableDesc')">
        <Toggle :checked="enabled" @change="onToggleEnabled" />
      </GlassRow>
      <GlassRow :title="$t('settings.cast.port')" :desc="$t('settings.cast.portDesc')">
        <input
          v-model.number="port"
          type="number"
          min="1"
          max="65535"
          class="stage-field w-28 py-2 font-mono tabular-nums"
          @change="onPortChange"
        />
      </GlassRow>
      <div class="space-y-2 px-4 py-3.5 md:px-5">
        <div class="flex flex-wrap gap-2">
          <button
            type="button"
            class="stage-btn"
            @click="castWindowOpen ? closeWindow() : openWindow()"
          >
            <component :is="castWindowOpen ? X : AppWindow" :size="15" />
            {{ castWindowOpen ? $t("settings.cast.closeWindow") : $t("settings.cast.openWindow") }}
          </button>
          <button
            type="button"
            :class="running ? 'stage-btn' : 'stage-btn-primary'"
            @click="running ? stopCast() : startCast()"
          >
            <component :is="running ? Square : Play" :size="14" />
            {{ running ? $t("settings.cast.stop") : $t("settings.cast.start") }}
          </button>
        </div>
        <p class="text-xs leading-relaxed text-(--muted)">{{ $t("settings.cast.windowHint") }}</p>
        <p v-if="statusMsg" class="text-sm" :class="statusMsgColor">{{ statusMsg }}</p>
      </div>
    </GlassSection>

    <GlassSection :title="$t('settings.cast.connection')">
      <div v-if="running" class="space-y-3 px-4 py-3.5 md:px-5">
        <div v-for="item in urls" :key="item.label">
          <p class="mb-1 text-xs text-(--muted)">{{ $t(item.label) }}</p>
          <code
            class="block rounded-lg border border-(--rule) bg-black/25 px-3 py-2 font-mono text-xs break-all text-(--improved) select-text"
            >{{ item.url }}</code
          >
        </div>
        <p class="text-xs leading-relaxed text-(--muted)">
          {{ $t("settings.cast.smallScreenHint") }}
        </p>
      </div>
      <p v-else class="px-4 py-3.5 text-sm text-(--muted) md:px-5">
        {{ $t("settings.cast.notRunning") }}
      </p>
    </GlassSection>

    <GlassSection :title="$t('settings.cast.performance')" :desc="$t('settings.cast.perfHint')">
      <GlassRow
        v-for="s in perfSliders"
        :key="s.label"
        :title="`${$t(s.label)}（${s.format(s.model.value)}）`"
        stack
      >
        <Slider
          v-model="s.model.value"
          :min="s.min"
          :max="s.max"
          :step="s.step"
          @change="s.onChange"
        >
          {{ `${s.min}/${s.max}` }}
        </Slider>
      </GlassRow>
      <!-- 宽高都填 0 时跟随投屏窗口当前尺寸 -->
      <GlassRow :title="$t('settings.cast.resolution')" :desc="$t('settings.cast.resolutionDesc')">
        <div class="flex items-center gap-2">
          <input
            v-model.number="castWidth"
            type="number"
            min="0"
            max="1920"
            step="1"
            class="stage-field w-24 py-2 font-mono tabular-nums"
            @change="onResolutionChange"
          />
          <span class="text-(--muted)">×</span>
          <input
            v-model.number="castHeight"
            type="number"
            min="0"
            max="1920"
            step="1"
            class="stage-field w-24 py-2 font-mono tabular-nums"
            @change="onResolutionChange"
          />
        </div>
      </GlassRow>
      <GlassRow :title="$t('settings.cast.vivid')" :desc="$t('settings.cast.vividDesc')">
        <Toggle :checked="vivid" @change="onVividChange" />
      </GlassRow>
    </GlassSection>

    <GlassSection
      :title="$t('settings.cast.characterAdjust')"
      :desc="$t('settings.cast.characterAdjustDesc')"
    >
      <GlassRow
        v-for="s in charSliders"
        :key="s.label"
        :title="`${$t(s.label)}（${s.format(s.model.value)}）`"
        stack
      >
        <Slider
          v-model="s.model.value"
          :min="s.min"
          :max="s.max"
          :step="s.step"
          @change="s.onChange"
        >
          {{ `${s.min}/${s.max}` }}
        </Slider>
      </GlassRow>
    </GlassSection>

    <GlassSection
      :title="$t('settings.cast.dialogAdjust')"
      :desc="$t('settings.cast.dialogAdjustDesc')"
    >
      <GlassRow
        :title="$t('settings.cast.dialogHide.title')"
        :desc="$t('settings.cast.dialogHide.desc')"
      >
        <Toggle :checked="dialogHidden" @change="onDialogHiddenChange" />
      </GlassRow>
      <GlassRow
        v-for="s in dialogSliders"
        :key="s.label"
        :title="`${$t(s.label)}（${s.format(s.model.value)}）`"
        stack
      >
        <Slider
          v-model="s.model.value"
          :min="s.min"
          :max="s.max"
          :step="s.step"
          @change="s.onChange"
        >
          {{ `${s.min}/${s.max}` }}
        </Slider>
      </GlassRow>
    </GlassSection>
  </div>
</template>

<script setup lang="ts">
import { saveEnvConfigSettings } from "@/api/services/config";
import GlassRow from "@/components/ui/GlassRow.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { AppWindow, Play, Square, X } from "@lucide/vue";
import { computed, onActivated, onMounted, onUnmounted, ref, type Ref } from "vue";
import { useI18n } from "vue-i18n";
import { Slider, Toggle } from "../../base";

interface CastStatus {
  enabled: boolean;
  port: number;
  fps: number;
  quality: number;
  width: number;
  height: number;
  vivid: boolean;
  charScale: number;
  charOffsetX: number;
  charOffsetY: number;
  dialogWidth: number;
  dialogHeight: number;
  dialogFontSize: number;
  dialogBgOpacity: number;
  dialogHidden: boolean;
  running: boolean;
  castWindowOpen: boolean;
  lanUrls: string[];
  pageUrl: string;
  streamUrl: string;
}

interface SliderItem {
  label: string;
  model: Ref<number>;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
  onChange: () => void;
}

const { t } = useI18n();

const MSG_MUTED = "text-(--muted)";
const MSG_OK = "text-(--improved)";
const MSG_ERR = "text-red-300";

const status = ref<CastStatus | null>(null);
const enabled = computed(() => status.value?.enabled ?? false);
const running = computed(() => status.value?.running ?? false);
const castWindowOpen = computed(() => status.value?.castWindowOpen ?? false);

const port = ref(1470);
const fps = ref(15);
const quality = ref(80);
const castWidth = ref(0);
const castHeight = ref(0);
const vivid = ref(false);
const charScale = ref(1);
const charOffsetX = ref(0);
const charOffsetY = ref(0);
const dialogWidth = ref(70);
const dialogHeight = ref(40);
const dialogFontSize = ref(20);
const dialogBgOpacity = ref(70);
const dialogHidden = ref(false);

const urls = computed(() => [
  { label: "settings.cast.streamUrlLabel", url: status.value?.streamUrl ?? "" },
  { label: "settings.cast.pageUrlLabel", url: status.value?.pageUrl ?? "" },
]);

const round = (v: number) => String(Math.round(v));
const withUnit = (unit: string) => (v: number) => `${Math.round(v)}${unit}`;

const perfSliders: SliderItem[] = [
  {
    label: "settings.cast.fps",
    model: fps,
    min: 1,
    max: 30,
    step: 1,
    format: round,
    onChange: onFpsChange,
  },
  {
    label: "settings.cast.quality",
    model: quality,
    min: 1,
    max: 100,
    step: 1,
    format: round,
    onChange: onQualityChange,
  },
];

// 作用于投屏窗口的角色舞台层
const charSliders: SliderItem[] = [
  {
    label: "settings.cast.charScale",
    model: charScale,
    min: 0.5,
    max: 2,
    step: 0.05,
    format: (v) => v.toFixed(2),
    onChange: onCharTuneChange,
  },
  {
    label: "settings.cast.charOffsetX",
    model: charOffsetX,
    min: -400,
    max: 400,
    step: 10,
    format: withUnit("px"),
    onChange: onCharTuneChange,
  },
  {
    label: "settings.cast.charOffsetY",
    model: charOffsetY,
    min: -400,
    max: 400,
    step: 10,
    format: withUnit("px"),
    onChange: onCharTuneChange,
  },
];

// 宽度即左右留白，高度即整体元素高度
const dialogSliders: SliderItem[] = [
  {
    label: "settings.cast.dialogWidth",
    model: dialogWidth,
    min: 30,
    max: 100,
    step: 5,
    format: withUnit("%"),
    onChange: onDialogTuneChange,
  },
  {
    label: "settings.cast.dialogHeight",
    model: dialogHeight,
    min: 10,
    max: 100,
    step: 5,
    format: withUnit("vh"),
    onChange: onDialogTuneChange,
  },
  {
    label: "settings.cast.dialogFontSize",
    model: dialogFontSize,
    min: 12,
    max: 40,
    step: 1,
    format: withUnit("px"),
    onChange: onDialogTuneChange,
  },
  {
    label: "settings.cast.dialogBgOpacity",
    model: dialogBgOpacity,
    min: 0,
    max: 100,
    step: 5,
    format: withUnit("%"),
    onChange: onDialogTuneChange,
  },
];

const statusMsg = ref("");
const statusMsgColor = ref(MSG_MUTED);
let msgTimer: ReturnType<typeof setTimeout> | null = null;

function setMsg(msg: string, color = MSG_MUTED) {
  statusMsg.value = msg;
  statusMsgColor.value = color;
  if (msgTimer) clearTimeout(msgTimer);
  msgTimer = setTimeout(() => {
    statusMsg.value = "";
  }, 6000);
}

async function refresh() {
  try {
    const s = await invoke<CastStatus>("cast_get_status");
    status.value = s;
    port.value = s.port;
    fps.value = s.fps;
    quality.value = s.quality;
    castWidth.value = s.width;
    castHeight.value = s.height;
    vivid.value = s.vivid;
    charScale.value = s.charScale ?? 1;
    charOffsetX.value = s.charOffsetX ?? 0;
    charOffsetY.value = s.charOffsetY ?? 0;
    dialogWidth.value = s.dialogWidth ?? 70;
    dialogHeight.value = s.dialogHeight ?? 40;
    dialogFontSize.value = s.dialogFontSize ?? 20;
    dialogBgOpacity.value = s.dialogBgOpacity ?? 70;
    dialogHidden.value = s.dialogHidden ?? false;
  } catch (e) {
    setMsg(t("settings.cast.loadFailed", { error: String(e) }), MSG_ERR);
  }
}

/** 保存到后端 settings.json（Rust 侧读取的存储） */
async function save(values: Record<string, string>): Promise<boolean> {
  try {
    await saveEnvConfigSettings(values);
    return true;
  } catch (e) {
    setMsg(t("settings.cast.saveFailed", { error: String(e) }), MSG_ERR);
    return false;
  }
}

async function onToggleEnabled(value: boolean) {
  if (!(await save({ "cast.enabled": String(value) }))) return;
  if (value) {
    // 打开时顺手现在就开一次，方便即时体验（不开的话要等下次启动才生效）
    await startCast();
  }
  await refresh();
}

async function onPortChange() {
  const p = Math.round(port.value);
  if (!(p >= 1 && p <= 65535)) {
    port.value = status.value?.port ?? 1470;
    return;
  }
  port.value = p;
  const ok = await save({ "cast.port": String(p) });
  if (ok) setMsg(t("settings.cast.portChangedRestartHint"));
}

async function onFpsChange() {
  await save({ "cast.fps": String(fps.value) });
}

async function onQualityChange() {
  await save({ "cast.quality": String(quality.value) });
}

async function onResolutionChange() {
  const w = Math.round(castWidth.value);
  const h = Math.round(castHeight.value);
  if (!(w >= 0 && w <= 1920 && h >= 0 && h <= 1920)) {
    castWidth.value = status.value?.width ?? 0;
    castHeight.value = status.value?.height ?? 0;
    return;
  }
  castWidth.value = w;
  castHeight.value = h;
  const ok = await save({ "cast.width": String(w), "cast.height": String(h) });
  if (ok) setMsg(t("settings.cast.resolutionChangedHint"));
}

// vivid 色彩增强：编码时生效（下一路串流连接即用新设置，无需重启服务）
async function onVividChange(value: boolean) {
  if (!(await save({ "cast.vivid": String(value) }))) return;
  await refresh();
}

// 调参广播：保存后把整套参数发给已打开的投屏窗口即时生效（挂载时还有 cast_get_status 兜底）
async function broadcastCastConfig() {
  try {
    await emit("cast:config", {
      charScale: charScale.value,
      charOffsetX: charOffsetX.value,
      charOffsetY: charOffsetY.value,
      dialogWidth: dialogWidth.value,
      dialogHeight: dialogHeight.value,
      dialogFontSize: dialogFontSize.value,
      dialogBgOpacity: dialogBgOpacity.value,
      dialogHidden: dialogHidden.value,
    });
  } catch (e) {
    console.warn("广播投屏调参失败:", e);
  }
}

async function onCharTuneChange() {
  const ok = await save({
    "cast.char_scale": String(charScale.value),
    "cast.char_offset_x": String(charOffsetX.value),
    "cast.char_offset_y": String(charOffsetY.value),
  });
  if (!ok) return;
  setMsg(t("settings.cast.tuneChangedHint"));
  await broadcastCastConfig();
}

async function onDialogTuneChange() {
  const ok = await save({
    "cast.dialog_width": String(dialogWidth.value),
    "cast.dialog_height": String(dialogHeight.value),
    "cast.dialog_font_size": String(dialogFontSize.value),
    "cast.dialog_bg_opacity": String(dialogBgOpacity.value),
  });
  if (!ok) return;
  setMsg(t("settings.cast.tuneChangedHint"));
  await broadcastCastConfig();
}

// 隐藏对话框：整层对话不显示（只留背景 + 角色舞台）
async function onDialogHiddenChange(value: boolean) {
  if (!(await save({ "cast.dialog_hidden": String(value) }))) return;
  setMsg(t("settings.cast.tuneChangedHint"));
  await broadcastCastConfig();
}

async function openWindow() {
  try {
    await invoke("cast_open_window");
    await refresh();
    setMsg(t("settings.cast.windowOpen"), MSG_OK);
  } catch (e) {
    setMsg(t("settings.cast.actionFailed", { error: String(e) }), MSG_ERR);
  }
}

async function closeWindow() {
  try {
    await invoke("cast_close_window");
    await refresh();
    setMsg(t("settings.cast.windowClosed"));
  } catch (e) {
    setMsg(t("settings.cast.actionFailed", { error: String(e) }), MSG_ERR);
  }
}

async function startCast() {
  try {
    await invoke("cast_start");
    await refresh();
    setMsg(t("settings.cast.runningStatus"), MSG_OK);
  } catch (e) {
    setMsg(t("settings.cast.startFailed", { error: String(e) }), MSG_ERR);
  }
}

async function stopCast() {
  try {
    await invoke("cast_stop");
    await refresh();
    setMsg(t("settings.cast.stopped"));
  } catch (e) {
    setMsg(t("settings.cast.stopFailed", { error: String(e) }), MSG_ERR);
  }
}

let unlistenCastWindow: UnlistenFn | null = null;

onMounted(async () => {
  await refresh();
  // 用户直接点投屏窗口的 X 关闭时，同步按钮状态
  unlistenCastWindow = await listen<boolean>("cast-window:state", async () => {
    await refresh();
  });
});

onActivated(async () => {
  // KeepAlive 缓存下重新切回本页时刷新一次状态
  await refresh();
});

onUnmounted(() => {
  if (msgTimer) clearTimeout(msgTimer);
  unlistenCastWindow?.();
});
</script>
