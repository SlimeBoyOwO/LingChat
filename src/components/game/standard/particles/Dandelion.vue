<template>
  <canvas ref="canvasRef" class="dandelion-layer"></canvas>
</template>

<script setup lang="ts">
import { ref } from "vue";
import { useFallingParticle } from "./hooks/useFallingParticle";
import { dandelion } from "./config/dandelion";

/**
 * 蒲公英。
 *
 * 冠毛种子几乎飘着走：落速极慢，横向风占主导，自转也压得很轻。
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

useFallingParticle(canvasRef, props, dandelion);
</script>

<style scoped>
.dandelion-layer {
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
