<template>
  <canvas ref="canvasRef" class="confetti-layer"></canvas>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { useFallingParticle } from "./hooks/useFallingParticle";
import { confetti } from "./config/confetti";

/**
 * 彩带。
 *
 * 波浪飘带落得快、翻得急，自转幅度也大。
 * 与雪、樱花共用同一套渲染场，绘制细节见 hooks/useFallingField.ts。
 */
const props = withDefaults(
  defineProps<{
    enabled?: boolean;
    /** 密度倍率，0 到 2 */
    intensity?: number;
  }>(),
  {
    enabled: true,
    intensity: 1,
  },
);

const canvasRef = ref<HTMLCanvasElement | null>(null);

useFallingParticle(canvasRef, props, confetti);
</script>

<style scoped>
.confetti-layer {
  position: absolute;
  top: 0;
  left: 0;
  display: block;
  width: 100%;
  height: 100%;
  pointer-events: none;
  z-index: -1;
}
</style>
