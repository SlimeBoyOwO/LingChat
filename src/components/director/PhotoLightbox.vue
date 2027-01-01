<template>
  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-200 ease-out"
      enter-from-class="opacity-0"
      leave-active-class="transition duration-150 ease-in"
      leave-to-class="opacity-0"
    >
      <div
        v-if="src"
        ref="overlay"
        tabindex="-1"
        class="fixed inset-0 z-[9999] flex items-center justify-center overflow-hidden bg-black/55 p-[3vh] backdrop-blur-xl outline-none"
        @click.self="emit('close')"
      >
        <PhotoDetailLayout :detail="detail" @close="emit('close')">
          <img
            :src="src"
            class="max-h-[88vh] rounded-xl object-contain shadow-2xl shadow-black/60 transition-[max-width] duration-700"
            :class="detail ? 'max-w-[94vw] md:max-w-[46vw]' : 'max-w-[94vw]'"
            @click="emit('close')"
          />
          <template v-if="$slots.default" #controls>
            <slot />
          </template>
          <template v-if="$slots.side" #side>
            <slot name="side" />
          </template>
        </PhotoDetailLayout>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import PhotoDetailLayout from "@/components/ui/PhotoDetailLayout.vue";

const props = defineProps<{ src: string; detail?: boolean }>();
const emit = defineEmits<{ close: [] }>();

const overlay = ref<HTMLElement | null>(null);
// 承载焦点，避免 Esc 等按键被下层弹窗拦截
const focusOverlay = () => overlay.value?.focus({ preventScroll: true });

const onKey = (e: KeyboardEvent) => {
  if (e.key === "Escape") emit("close");
};
watch(
  () => props.src,
  (src) => {
    if (src) focusOverlay();
  },
  { flush: "post" },
);
onMounted(() => {
  focusOverlay();
  window.addEventListener("keydown", onKey);
});
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>
