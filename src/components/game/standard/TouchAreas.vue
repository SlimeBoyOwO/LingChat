<template>
  <div ref="rootRef" class="pointer-events-none absolute inset-0 z-30 overflow-hidden">
    <!-- viewBox 取 1×1 且 preserveAspectRatio 为 none：SVG 自己的盒子已经被摆成立绘的
         绘制矩形，于是 user 坐标就是图片归一化坐标，取点只需按元素矩形做一次除法 -->
    <TouchParticles ref="particlesRef" />
    <svg
      v-if="rect"
      ref="svgRef"
      class="pointer-events-auto absolute touch-none"
      :style="rectStyle"
      viewBox="0 0 1 1"
      preserveAspectRatio="none"
      @pointerdown="handleDown"
    >
      <template v-for="(polygon, index) in polygons" :key="index">
        <polygon
          v-if="isGlowing"
          :points="toPoints(polygon)"
          vector-effect="non-scaling-stroke"
          class="polygon-glow"
        />
        <polygon
          v-if="isGlowing"
          :points="toPoints(polygon)"
          vector-effect="non-scaling-stroke"
          class="polygon-flow"
        />
      </template>
    </svg>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";

import { loadImageAspect } from "@/composables/role/useRoleAvatar";
import {
  createPetSound,
  PARTICLE_TRAIL_DISTANCE,
  PET_SOUND_INTERVAL_MS,
} from "@/composables/usePetSound";
import { useGameStore } from "@/stores/modules/game";
import { unlockAchievement } from "@/api/services/achievement";
import type { GameRole } from "@/stores/modules/game/state";
import {
  fitFromObjectFit,
  hitRegion,
  touchRegionMessage,
  imageRectInBox,
  parseBodyPart,
  resolveCostumeKey,
  type CostumeRegions,
  type LegacyFrame,
  type TouchPolygon,
} from "./touch-regions";
import { createStrokeTracker } from "../live2d/live2d-touch";
import TouchParticles from "../live2d/TouchParticles.vue";

const props = defineProps<{
  role: GameRole;
  /** 与 ImageAcrossFade 用的是同一个取值，叠层据此还原立绘的实际落位 */
  objectFit: string;
  /** 立绘 URL，用来取图片自然尺寸算宽高比 */
  src: string;
}>();

const gameStore = useGameStore();

/** 连点保护。真正的闸门是 currentStatus，它挡住连点堆 LLM 回合。 */
const CLICK_DEBOUNCE_MS = 300;

const rootRef = ref<HTMLDivElement | null>(null);
const svgRef = ref<SVGSVGElement | null>(null);
const particlesRef = ref<InstanceType<typeof TouchParticles> | null>(null);
const boxAspect = ref(0);
const imageAspect = ref(0);

const isGlowing = ref(false);
let glowTimeout: ReturnType<typeof setTimeout> | null = null;
let lastClickAt = 0;
let observer: ResizeObserver | null = null;
let imageToken = 0;

// 手势判定与 Live2D 共用同一套：累计路径够长算抚摸，否则算戳
const stroke = createStrokeTracker();
const petSound = createPetSound();
let soundElapsed = 0;
let frameAt = 0;
let frameId = 0;
let trailX = 0;
let trailY = 0;
let trailDistance = 0;

const fit = computed(() => fitFromObjectFit(props.objectFit));

const rect = computed(() => {
  if (!boxAspect.value || !imageAspect.value) return null;
  return imageRectInBox(boxAspect.value, imageAspect.value, fit.value);
});

const rectStyle = computed(() => {
  const value = rect.value;
  if (!value) return undefined;
  return {
    left: `${value.x * 100}%`,
    top: `${value.y * 100}%`,
    width: `${value.width * 100}%`,
    height: `${value.height * 100}%`,
  };
});

/** 旧坐标要靠当次的盒子与图片比例才能换算到图片坐标；拿不到就不渲染，宁可不显示也不画错 */
const legacyFrame = computed<LegacyFrame | null>(() => {
  if (!boxAspect.value || !imageAspect.value) return null;
  return { boxAspect: boxAspect.value, imageAspect: imageAspect.value, fit: fit.value };
});

const regions = computed<CostumeRegions | null>(() => {
  const { costumes } = parseBodyPart(props.role.bodyPart, legacyFrame.value);
  return costumes[resolveCostumeKey(props.role.clothesName)] ?? null;
});

const polygons = computed<TouchPolygon[]>(() =>
  Object.values(regions.value ?? {}).flatMap((region) => region.polygons),
);

const toPoints = (polygon: TouchPolygon) => polygon.map(([x, y]) => `${x},${y}`).join(" ");

function measureBox() {
  const element = rootRef.value;
  if (!element) return;
  const { width, height } = element.getBoundingClientRect();
  boxAspect.value = height > 0 ? width / height : 0;
}

async function measureImage(url: string) {
  const token = ++imageToken;
  imageAspect.value = 0;
  // 取不到自然尺寸就不渲染区域，静默降级
  const aspect = await loadImageAspect(url);
  if (token !== imageToken || !aspect) return;
  imageAspect.value = aspect;
}

/** 视口坐标换到图片归一化坐标再查部位，出了立绘矩形自然落空 */
function partAt(clientX: number, clientY: number): string | null {
  const svgRect = svgRef.value?.getBoundingClientRect();
  if (!svgRect?.width || !svgRect.height || !regions.value) return null;
  return hitRegion(
    regions.value,
    (clientX - svgRect.left) / svgRect.width,
    (clientY - svgRect.top) / svgRect.height,
  );
}

function handleDown(event: PointerEvent) {
  if (event.button !== 0) return;
  if (gameStore.currentStatus !== "input") return;
  const part = partAt(event.clientX, event.clientY);
  if (!stroke.begin(part, event.clientX, event.clientY, performance.now())) return;
  trailX = event.clientX;
  trailY = event.clientY;
  trailDistance = 0;
  petSound.reset(); // 每次摸都从根音起，听感一致
  soundElapsed = 0;
  petSound.play();
  frameAt = performance.now();
  startLoop();
  // 监听挂 window：拖出立绘矩形也要继续收移动与抬手
  window.addEventListener("pointermove", handleMove, { passive: true });
  window.addEventListener("pointerup", handleUp, { passive: true });
  window.addEventListener("pointercancel", handleCancel, { passive: true });
  window.addEventListener("blur", handleCancel);
}

function handleMove(event: PointerEvent) {
  if (!stroke.active) return;
  const part = partAt(event.clientX, event.clientY);
  trailDistance += Math.hypot(event.clientX - trailX, event.clientY - trailY);
  trailX = event.clientX;
  trailY = event.clientY;
  if (part && trailDistance >= PARTICLE_TRAIL_DISTANCE) {
    trailDistance = 0;
    particlesRef.value?.spawn(event.clientX, event.clientY);
  }
  stroke.move(part, event.clientX, event.clientY, performance.now());
}

/** 抬手结算：够得上抚摸发抚摸的话，否则按原来的戳处理 */
function handleUp() {
  if (!stroke.active) return;
  const { part, stroked } = stroke.end();
  stopGesture();
  if (!part || gameStore.currentStatus !== "input") return;
  const now = Date.now();
  if (now - lastClickAt < CLICK_DEBOUNCE_MS) return;
  lastClickAt = now;
  unlockAchievement("first_touch").catch(console.error);

  const message = touchRegionMessage(regions.value?.[part]?.message, gameStore.userName, stroked);
  gameStore.currentStatus = "thinking";
  invoke("send_system_message", { text: message }).catch((error) => {
    console.error("发送消息失败:", error);
    gameStore.currentStatus = "input";
  });
}

/** 指针被收走或窗口失焦：放弃这次手势，不发消息 */
function handleCancel() {
  if (!stroke.active) return;
  stroke.cancel();
  stopGesture();
}

function stopGesture() {
  stopLoop();
  window.removeEventListener("pointermove", handleMove);
  window.removeEventListener("pointerup", handleUp);
  window.removeEventListener("pointercancel", handleCancel);
  window.removeEventListener("blur", handleCancel);
}

/** 按住期间每帧推进音效节拍，与 Live2D 同一套间隔 */
function tick() {
  if (!stroke.active) {
    frameId = 0;
    return;
  }
  const now = performance.now();
  // 夹住 dt：掉帧之后一次积分过头会连播好几声
  const dt = Math.min(64, Math.max(0, now - frameAt));
  frameAt = now;
  stroke.update(now);
  if (stroke.part !== null) {
    soundElapsed += dt;
    if (soundElapsed >= PET_SOUND_INTERVAL_MS) {
      soundElapsed -= PET_SOUND_INTERVAL_MS;
      petSound.play();
    }
  } else {
    soundElapsed = 0;
  }
  frameId = requestAnimationFrame(tick);
}

function startLoop() {
  if (frameId) return;
  frameId = requestAnimationFrame(tick);
}

function stopLoop() {
  if (frameId) cancelAnimationFrame(frameId);
  frameId = 0;
}

watch(() => props.src, measureImage, { immediate: true });

watch(
  () => gameStore.command,
  (command) => {
    if (glowTimeout) {
      clearTimeout(glowTimeout);
      glowTimeout = null;
    }
    if (command !== "touch") {
      isGlowing.value = false;
      handleCancel(); // 退出触摸模式时放弃进行中的手势
      return;
    }
    // 进触摸模式时脉冲三秒，提示哪些地方能摸
    isGlowing.value = true;
    glowTimeout = setTimeout(() => {
      isGlowing.value = false;
      glowTimeout = null;
    }, 3000);
  },
  { immediate: true },
);

onMounted(() => {
  measureBox();
  observer = new ResizeObserver(measureBox);
  if (rootRef.value) observer.observe(rootRef.value);
});

onBeforeUnmount(() => {
  handleCancel();
  observer?.disconnect();
  observer = null;
  if (glowTimeout) clearTimeout(glowTimeout);
  glowTimeout = null;
});
</script>

<style scoped>
@reference "tailwindcss";

/* 触摸区域高亮整体不用 filter。原实现用一条四层 drop-shadow 链并逐帧改它的
   半径，每帧都要重跑滤镜图；即使改成常量，单次栅格化这条链也仍有一次可见的
   顿挫。改为纯描边 + 虚线流动，只走绘制路径。
   颜色取青色（同 GameDialog 分割线与桌宠外框）：白色描边在浅色立绘上看不见。 */
.polygon-glow {
  fill: none;
  stroke: rgba(34, 211, 238, 0.4);
  stroke-width: 2;
  animation: border-glow-pulse 3s ease-in-out forwards;
}

/* 亮段沿轮廓流动：dasharray 定出"一段亮 + 一段空"，动画只推 dashoffset，
   一个周期内首尾相接，循环无缝。*/
.polygon-flow {
  fill: none;
  stroke: rgba(34, 211, 238, 0.95);
  stroke-width: 2;
  stroke-dasharray: 10 46;
  animation:
    border-glow-pulse 3s ease-in-out forwards,
    border-glow-flow 1.6s linear infinite;
}

@keyframes border-glow-pulse {
  0% {
    opacity: 0;
  }
  15% {
    opacity: 1;
  }
  50% {
    opacity: 1;
  }
  70% {
    opacity: 0.75;
  }
  85% {
    opacity: 0.35;
  }
  100% {
    opacity: 0;
  }
}

/* 位移量等于 dasharray 一个周期（10 + 46），结尾与开头重合，循环处不跳变 */
@keyframes border-glow-flow {
  from {
    stroke-dashoffset: 56;
  }
  to {
    stroke-dashoffset: 0;
  }
}
</style>
