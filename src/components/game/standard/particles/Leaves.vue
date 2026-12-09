<template>
  <canvas ref="canvasRef" class="leaves-layer"></canvas>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { useFallingParticle } from "./hooks/useFallingParticle";
import { leaves } from "./config/leaves";

/**
 * 落叶。
 *
 * 叶片比花瓣重，落得更快、风更斜，翻面时几乎只剩一条线。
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

useFallingParticle(canvasRef, props, leaves);
</script>

<style scoped>
.leaves-layer {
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
