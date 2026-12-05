<template>
  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-300 ease-out"
      enter-from-class="opacity-0"
      leave-active-class="transition duration-200 ease-in"
      leave-to-class="opacity-0"
    >
      <div
        v-if="open"
        class="glass-stage fixed inset-0 z-1100 overflow-hidden bg-black/55 text-(--ink) backdrop-blur-xl"
        role="dialog"
        aria-modal="true"
        :aria-label="label"
        @click.self="emit('close')"
      >
        <button
          type="button"
          class="stage-icon-btn absolute top-[max(8px,var(--safe-area-inset-top))] right-[max(12px,var(--safe-area-inset-right))] z-10 size-[34px]"
          :aria-label="t('common.close')"
          :title="t('common.close')"
          @click="emit('close')"
        >
          <X :size="18" />
        </button>
        <div class="stage-body absolute flex justify-center" @click.self="emit('close')">
          <slot />
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { onBeforeUnmount, watch } from "vue";
import { X } from "@lucide/vue";
import { useI18n } from "vue-i18n";

/** 相册式全屏层：模糊背后画面并压一层深色遮罩，内容直接铺在上面。 */
const props = defineProps<{ open: boolean; label?: string }>();
const emit = defineEmits<{ close: [] }>();
const { t } = useI18n();

const onKey = (e: KeyboardEvent) => {
  if (e.key === "Escape" && !e.repeat) emit("close");
};
watch(
  () => props.open,
  (open) => {
    if (open) window.addEventListener("keydown", onKey);
    else window.removeEventListener("keydown", onKey);
  },
  { immediate: true },
);
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>

<style scoped>
.stage-body {
  inset: max(46px, var(--safe-area-inset-top)) max(3vh, var(--safe-area-inset-right))
    max(3vh, var(--safe-area-inset-bottom)) max(3vh, var(--safe-area-inset-left));
}
@media (width < 48rem) {
  .stage-body {
    inset: max(44px, var(--safe-area-inset-top)) max(12px, var(--safe-area-inset-right))
      max(12px, var(--safe-area-inset-bottom)) max(12px, var(--safe-area-inset-left));
  }
}
</style>
