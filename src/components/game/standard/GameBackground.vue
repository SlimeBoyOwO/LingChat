<template>
  <!-- 背景图 + 背景光照滤镜 -->
  <div v-if="backgroundSrc" class="fixed inset-0" :style="bgLightingFilter">
    <ImageAcrossFade
      ref="imageFadeRef"
      class="game-background"
      :src="backgroundSrc"
      position="center center"
      object-fit="cover"
      :duration="uiStore.currentBackgroundTransition"
    />
  </div>

  <!-- 粒子特效层：独立于背景图，透明背景时依然显示 -->
  <!-- isolation: isolate 建立独立层叠上下文，把粒子组件内部的 z-index 限制在本层内，
       防止其逃逸到根层叠上下文盖过 UI 面板 -->
  <div class="pointer-events-none absolute inset-0" style="isolation: isolate">
    <StarField
      ref="starfieldRef"
      v-if="uiStore.currentBackgroundEffect === 'StarField'"
      :enabled="starfieldEnabled"
      :star-count="starCount"
      :scroll-speed="scrollSpeed"
      :colors="starColors"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
      @ready="onStarfieldReady"
    />
    <Sakura
      v-if="uiStore.currentBackgroundEffect === 'Sakura'"
      :enabled="true"
      :intensity="1.5"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Fireworks
      v-if="uiStore.currentBackgroundEffect === 'Fireworks'"
      :enabled="true"
      :intensity="1.5"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <!-- 星辉：原桌宠专用粒子，主界面按全屏尺度放大数量（桌宠圆头像用 60/0.2） -->
    <BAParticles
      v-if="uiStore.currentBackgroundEffect === 'BA'"
      :enabled="true"
      :particle-count="150"
      :speed="0.4"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Fireflies
      v-if="uiStore.currentBackgroundEffect === 'Fireflies'"
      :enabled="true"
      :intensity="1"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <MeteorShower
      v-if="uiStore.currentBackgroundEffect === 'MeteorShower'"
      :enabled="true"
      :intensity="1"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Leaves
      v-if="uiStore.currentBackgroundEffect === 'Leaves'"
      :enabled="true"
      :intensity="1.5"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Dandelion
      v-if="uiStore.currentBackgroundEffect === 'Dandelion'"
      :enabled="true"
      :intensity="1"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Confetti
      v-if="uiStore.currentBackgroundEffect === 'Confetti'"
      :enabled="true"
      :intensity="1.5"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
  </div>

  <!-- 背景光照叠加层（在背景上方、角色下方） -->
  <div
    v-if="bgOverlayStyle"
    class="pointer-events-none absolute inset-0"
    :style="bgOverlayStyle as any"
  ></div>

  <!-- 天气层：与上面的氛围特效相互独立，两者可同时存在。
       刻意排在光照叠加层之后 —— 那层是带混合模式的暗角色罩，
       闪电画在它下面会被压暗。仍在角色与对话框之下 -->
  <div class="pointer-events-none absolute inset-0" style="isolation: isolate">
    <Drizzle
      v-if="uiStore.currentWeatherEffect === 'Drizzle'"
      :enabled="weatherEnabled"
      :intensity="drizzleIntensity"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Rain
      v-if="uiStore.currentWeatherEffect === 'Rain'"
      :enabled="weatherEnabled"
      :intensity="rainIntensity"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Thunderstorm
      v-if="uiStore.currentWeatherEffect === 'Thunderstorm'"
      :enabled="weatherEnabled"
      :intensity="thunderstormIntensity"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Snow
      v-if="uiStore.currentWeatherEffect === 'Snow'"
      :enabled="weatherEnabled"
      :intensity="snowIntensity"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Blizzard
      v-if="uiStore.currentWeatherEffect === 'Blizzard'"
      :enabled="weatherEnabled"
      :intensity="blizzardIntensity"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
    <Fog
      v-if="uiStore.currentWeatherEffect === 'Fog'"
      :enabled="weatherEnabled"
      :intensity="fogIntensity"
      :style="`z-index:${BACKGROUND_ZINDEX}`"
    />
  </div>

  <!-- 短效音效保留默认实现即可，不需要淡入淡出 -->
  <audio ref="soundEffectPlayer"></audio>

  <!-- 环境音多轨渲染（每轨独立交叉淡入淡出循环组件，最多8轨并行） -->
  <AmbientLoopPlayer
    v-for="d in displayTracks"
    :key="d.id"
    :src="srcOf(d)"
    :volume="d.volume"
    :loop="d.loop"
    :fade="d.fade"
    :paused="d.paused"
    :stopped="d.stopped"
    @stopped-done="onStoppedDone(d.id)"
  />
</template>

<script setup lang="ts">
import { ref, watch, computed, onMounted, onBeforeUnmount } from "vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { backgroundImageUrl } from "@/utils/backgroundImageUrl";
import { toPlayableMediaUrl } from "@/utils/mediaUrl";
import { volumeScaleOf } from "@/api/services/music";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { useGameStore } from "../../../stores/modules/game";
import ImageAcrossFade from "@/components/ui/ImageAcrossFade.vue";
import AmbientLoopPlayer from "@/components/ui/AmbientLoopPlayer.vue";
import StarField from "./particles/StarField.vue";
import Rain from "./particles/Rain.vue";
import Sakura from "./particles/Sakura.vue";
import Snow from "./particles/Snow.vue";
import Fireworks from "./particles/Fireworks.vue";
import BAParticles from "./particles/BAParticles.vue";
import Fireflies from "./particles/Fireflies.vue";
import MeteorShower from "./particles/MeteorShower.vue";
import Leaves from "./particles/Leaves.vue";
import Dandelion from "./particles/Dandelion.vue";
import Confetti from "./particles/Confetti.vue";
import Thunderstorm from "./particles/Thunderstorm.vue";
import Drizzle from "./particles/Drizzle.vue";
import Blizzard from "./particles/Blizzard.vue";
import Fog from "./particles/Fog.vue";

const uiStore = useUIStore();
const gameStore = useGameStore();

const backgroundSrc = computed(() => backgroundImageUrl(uiStore.currentBackground));

// 向全局 BGM 层（BgmLayer）登记「游戏渲染层在场」：
// /chat 与剧本编辑器试玩覆盖层都会挂载本组件，BgmLayer 据此决定是否允许出声
onMounted(() => uiStore.retainGameLayer());
onBeforeUnmount(() => uiStore.releaseGameLayer());

// 背景光照滤镜
const bgLightingFilter = computed(() => {
  const c = gameStore.currentScene?.lighting?.background;
  if (!c) return undefined;
  const parts: string[] = [];
  if (c.brightness !== 1.0) parts.push(`brightness(${c.brightness})`);
  if (c.contrast !== 1.0) parts.push(`contrast(${c.contrast})`);
  if (c.saturation !== 1.0) parts.push(`saturate(${c.saturation})`);
  if (c.glow_radius > 0) parts.push(`drop-shadow(0 0 ${c.glow_radius}px ${c.glow_color})`);
  if (c.sepia > 0) parts.push(`sepia(${c.sepia})`);
  return parts.length > 0 ? { filter: parts.join(" ") } : undefined;
});

// 背景光照叠加层（仅当 target 为 background 或 both 时启用）
const bgOverlayStyle = computed(() => {
  const l = gameStore.currentScene?.lighting;
  if (!l?.overlay_enabled) return undefined;
  if (l.overlay_target !== "background" && l.overlay_target !== "both") return undefined;
  const blend = l.blend_mode !== "normal" ? l.blend_mode : "overlay";
  return {
    background: `radial-gradient(circle at ${l.light_x}% ${l.light_y}%, ${l.overlay_color1} 0%, ${l.overlay_color2} ${l.overlay_radius}%)`,
    mixBlendMode: blend,
    opacity: l.overlay_opacity,
  };
});

// 背景效果 z-index 应该比其他组件高，否则会被覆盖
const BACKGROUND_ZINDEX = 114514;

// 仅保留不需要淡入淡出的短效音效
const soundEffectPlayer = ref<HTMLAudioElement | null>(null);

// 星空效果控制
const starfieldEnabled = ref<boolean>(true);
const starCount = ref<number>(200);
const scrollSpeed = ref<number>(0.4);
const starColors = ref<string[]>([
  "rgb(173, 216, 230)",
  "rgb(176, 224, 230)",
  "rgb(241, 141, 252)",
  "rgb(176, 230, 224)",
  "rgb(173, 230, 216)",
]);

// 天气层的开关是共用的，各档只差强度
const weatherEnabled = ref<boolean>(true);

const drizzleIntensity = ref<number>(1);
const rainIntensity = ref<number>(1);
const thunderstormIntensity = ref<number>(0.8);
const snowIntensity = ref<number>(1.5);
const blizzardIntensity = ref<number>(1);
const fogIntensity = ref<number>(1);

// 星空就绪回调
const onStarfieldReady = (instance: any): void => {
  console.debug("Starfield ready", instance);
};

// 只保留监听瞬时音效 (由于音效很短，不需要淡入淡出，保持原生调用)
// currentSoundEffect 存原始路径（与 music/ambient 同一约定），在此统一转换
watch(
  () => uiStore.currentSoundEffect,
  (rawPath: string | null | undefined) => {
    if (soundEffectPlayer.value && rawPath && rawPath !== "None") {
      // 重置 src 确保相同路径的重复事件也能触发播放
      soundEffectPlayer.value.pause();
      soundEffectPlayer.value.currentTime = 0;
      soundEffectPlayer.value.src = "";
      void toPlayableMediaUrl(rawPath)
        .then((url) => {
          if (!soundEffectPlayer.value) return;
          soundEffectPlayer.value.src = url;
          soundEffectPlayer.value.load();
          soundEffectPlayer.value.play().catch(() => {});
        })
        .catch((e) => console.warn("音效加载失败:", rawPath, e));
    }
  },
);

// ========== 环境音多轨管理 ==========
// 显示用轨道镜像：保留淡出期间的"离场"轨道，避免直接卸载造成点击
const displayTracks = ref<
  Array<{
    id: string;
    src: string;
    volume: number; // 0-1 有效音量
    loop: boolean;
    fade: boolean;
    paused: boolean;
    stopped: boolean;
  }>
>([]);

const effectiveVolume = (trackVolume: number, src: string) =>
  (trackVolume / 100) * (uiStore.ambientVolume / 100) * volumeScaleOf(src);

// 播放 URL 异步解析（Android 换 blob，见 toPlayableMediaUrl）
const playableSrcMap = ref(new Map<string, string>());
const resolvePlayableSrc = async (d: { id: string; src: string }) => {
  try {
    playableSrcMap.value.set(d.id, await toPlayableMediaUrl(d.src));
  } catch (e) {
    console.warn("环境音加载失败:", d.src, e);
  }
};

const srcOf = (d: { src: string; id: string }) =>
  playableSrcMap.value.get(d.id) ?? (d.src.startsWith("blob:") ? d.src : convertFileSrc(d.src));

// 同步 store 轨道到 displayTracks：新增则挂载，移除则标记离场触发淡出
watch(
  () => uiStore.ambientTracks,
  (newTracks) => {
    const storeIds = new Set(newTracks.map((t) => t.id));
    // 新增或同步已有（非离场）
    for (const t of newTracks) {
      const d = displayTracks.value.find((x) => x.id === t.id);
      if (!d) {
        const entry = {
          id: t.id,
          src: t.src,
          volume: effectiveVolume(t.volume, t.src),
          loop: t.loop,
          fade: t.fade ?? true,
          paused: t.paused ?? false,
          stopped: false,
        };
        displayTracks.value.push(entry);
        // 先以 asset URL 挂载，异步换 blob（Android 上 asset 协议有 1MB 响应上限）
        void resolvePlayableSrc(entry);
      } else if (!d.stopped) {
        d.src = t.src;
        d.volume = effectiveVolume(t.volume, t.src);
        d.loop = t.loop;
        d.fade = t.fade ?? true;
        d.paused = t.paused ?? false;
      }
    }
    // store 中已移除的标记离场，由组件淡出后回调清理
    for (const d of displayTracks.value) {
      if (!storeIds.has(d.id) && !d.stopped) d.stopped = true;
    }
  },
  // immediate：挂载前已在 store 里的轨道（启动恢复、从桌宠或主菜单回来）也要接上
  { deep: true, immediate: true },
);

// 全局环境音音量或文件相对音量变化时，刷新所有非离场轨道音量
watch(
  () => uiStore.ambientTracks.map((t) => [t.id, effectiveVolume(t.volume, t.src)] as const),
  (volumes) => {
    for (const [id, volume] of volumes) {
      const d = displayTracks.value.find((x) => x.id === id && !x.stopped);
      if (d) d.volume = volume;
    }
  },
);

// 组件淡出完成回调：从 displayTracks 移除并卸载
const onStoppedDone = (id: string) => {
  const idx = displayTracks.value.findIndex((x) => x.id === id);
  if (idx >= 0) displayTracks.value.splice(idx, 1);
  // 同步清理已解析的播放 URL，避免残留
  playableSrcMap.value.delete(id);
};
</script>

<style scoped>
.game-background {
  position: absolute;
  width: 100%;
  height: 100%;
  background-size: cover;
  background-position: center center;
  background-attachment: fixed;
  background-repeat: no-repeat;
  z-index: -2;
}
</style>
