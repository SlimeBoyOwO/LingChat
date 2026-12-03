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
        class="fixed inset-0 z-[2000] flex items-center justify-center overflow-hidden bg-black/55 p-[3vh] backdrop-blur-xl"
        @click.self="emit('close')"
      >
        <!-- 查看详情时照片退到左侧并微微倾斜，右侧留给详情 -->
        <div
          class="flex flex-col items-center gap-3 transition-transform duration-700 ease-[cubic-bezier(0.22,1,0.36,1)]"
          :class="
            detail
              ? 'max-md:-translate-y-[22vh] max-md:scale-75 md:-translate-x-[24vw] md:scale-90 md:-rotate-3'
              : ''
          "
          @click.self="emit('close')"
        >
          <img
            :src="src"
            class="max-h-[88vh] rounded-xl object-contain shadow-2xl shadow-black/60 transition-[max-width] duration-700"
            :class="detail ? 'max-w-[94vw] md:max-w-[46vw]' : 'max-w-[94vw]'"
            @click="emit('close')"
          />
          <div
            v-if="$slots.default"
            class="flex flex-wrap items-center justify-center gap-3 text-sm"
          >
            <slot />
          </div>
        </div>
        <Transition
          enter-active-class="transition duration-500 delay-200 ease-out"
          enter-from-class="opacity-0 translate-x-8"
          leave-active-class="transition duration-200 ease-in"
          leave-to-class="opacity-0 translate-x-8"
        >
          <div
            v-if="detail && $slots.side"
            class="absolute max-md:inset-x-4 max-md:bottom-[4vh] max-md:h-[40vh] md:top-1/2 md:right-[5vw] md:h-[76vh] md:w-[38vw] md:-translate-y-1/2"
          >
            <slot name="side" />
          </div>
        </Transition>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";

defineProps<{ src: string; detail?: boolean }>();
const emit = defineEmits<{ close: [] }>();

const onKey = (e: KeyboardEvent) => {
  if (e.key === "Escape") emit("close");
};
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));
</script>
