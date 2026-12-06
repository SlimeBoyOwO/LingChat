<template>
  <div
    ref="layer"
    class="journal-pane absolute"
    :class="
      active ? 'pointer-events-auto visible opacity-100' : 'pointer-events-none invisible opacity-0'
    "
    :data-active="active"
    :inert="!active"
  >
    <slot v-if="present" />
  </div>
</template>

<script setup lang="ts">
import { nextTick, ref, watch } from "vue";

const props = defineProps<{ active: boolean }>();
const layer = ref<HTMLElement>();
const present = ref(props.active);

watch(
  () => props.active,
  async (active, _, onCleanup) => {
    if (active) {
      present.value = true;
      return;
    }
    // 退场的内容保留到过渡结束，途中切回来时从当前透明度继续。
    let leaving = true;
    onCleanup(() => {
      leaving = false;
    });
    await nextTick();
    if (!leaving) return;
    const animations = layer.value?.getAnimations() ?? [];
    await Promise.allSettled(animations.map((animation) => animation.finished));
    if (leaving) present.value = false;
  },
);
</script>

<style scoped>
.journal-pane {
  transform: translateX(var(--pane-offset, 0.75rem));
  transition:
    opacity 0.22s ease,
    transform 0.26s cubic-bezier(0.22, 1, 0.36, 1),
    visibility 0s linear 0.26s;
}
.journal-pane[data-active="true"] {
  transform: none;
  transition-delay: 0s;
}
@media (prefers-reduced-motion: reduce) {
  .journal-pane {
    transition: none;
    transform: none;
  }
}
</style>
