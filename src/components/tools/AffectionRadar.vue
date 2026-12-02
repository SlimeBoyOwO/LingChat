<template>
  <figure class="min-w-0" :aria-labelledby="titleId">
    <figcaption :id="titleId" class="text-center text-[15px] font-semibold">{{ title }}</figcaption>
    <div class="radar-plot">
      <svg viewBox="-100 -100 200 200" aria-hidden="true">
        <polygon v-for="ring in rings" :key="ring" :points="ring" class="grid-line" />
        <line
          v-for="(axis, i) in axes"
          :key="i"
          x1="0"
          y1="0"
          :x2="axis.x"
          :y2="axis.y"
          class="grid-line"
        />
        <polygon
          :points="vertices.map(pointString).join(' ')"
          fill="currentColor"
          fill-opacity=".22"
          stroke="currentColor"
          stroke-width="2"
        />
        <circle
          v-for="(point, i) in vertices"
          :key="rows[i].key"
          :cx="point.x"
          :cy="point.y"
          :r="active === i ? 4 : 2.7"
          fill="currentColor"
        />
      </svg>
      <button
        v-for="(row, i) in rows"
        :key="row.key"
        type="button"
        class="axis"
        :class="{ below: row.value < 0 }"
        :aria-pressed="active === i"
        @focus="active = i"
        @pointerenter="active = i"
        @click="active = i"
      >
        <span>{{ row.label }}</span>
        <b class="tabular-nums">{{ Math.round(row.value) }}</b>
      </button>
    </div>
    <p v-if="rows[active]" class="radar-description">{{ rows[active].description }}</p>
  </figure>
</template>

<script setup lang="ts">
import { computed, ref, useId } from "vue";

const props = defineProps<{
  title: string;
  rows: { key: string; label: string; value: number; description: string }[];
}>();
const active = ref(0);
const titleId = useId();
const axes = Array.from({ length: 6 }, (_, i) => {
  const angle = -Math.PI / 2 + (i * Math.PI) / 3;
  return { x: 94 * Math.cos(angle), y: 94 * Math.sin(angle) };
});
const pointString = (p: { x: number; y: number }) => p.x + "," + p.y;
const rings = [0.25, 0.5, 0.75, 1].map((scale) =>
  axes.map((axis) => pointString({ x: axis.x * scale, y: axis.y * scale })).join(" "),
);
const vertices = computed(() =>
  props.rows.map((row, i) => {
    const scale = Math.min(100, Math.max(0, row.value)) / 100;
    return { x: axes[i].x * scale, y: axes[i].y * scale };
  }),
);
</script>

<style scoped>
.radar-plot {
  position: relative;
  width: 100%;
  aspect-ratio: 1.43;
  min-height: 195px;
  margin: 6px auto 2px;
  max-width: 360px;
}
.radar-plot svg {
  position: absolute;
  left: 22%;
  top: 13%;
  width: 56%;
  height: 74%;
  color: var(--plot-color);
}
.grid-line {
  fill: none;
  stroke: var(--rule);
  stroke-width: 1.2;
}
.axis {
  position: absolute;
  display: grid;
  justify-items: center;
  max-width: 30%;
  padding: 2px 4px;
  border-radius: 4px;
  color: var(--ink);
  cursor: pointer;
  overflow-wrap: anywhere;
  font-size: 13px;
  line-height: 1.2;
}
.axis b {
  color: var(--plot-color);
  font-size: 15px;
}
.axis.below b {
  color: var(--cool);
}
.axis[aria-pressed="true"] span {
  text-decoration: underline;
  text-decoration-color: var(--plot-color);
  text-underline-offset: 2px;
}
.axis:nth-of-type(1),
.axis:nth-of-type(4) {
  left: 50%;
  transform: translateX(-50%);
}
.axis:nth-of-type(1) {
  top: 0;
}
.axis:nth-of-type(4) {
  bottom: 0;
}
.axis:nth-of-type(2),
.axis:nth-of-type(3) {
  right: 0;
}
.axis:nth-of-type(5),
.axis:nth-of-type(6) {
  left: 0;
}
.axis:nth-of-type(2),
.axis:nth-of-type(6) {
  top: 22%;
}
.axis:nth-of-type(3),
.axis:nth-of-type(5) {
  bottom: 22%;
}
.radar-description {
  text-align: center;
  color: var(--muted);
  font-size: 13px;
  line-height: 1.5;
}
</style>
