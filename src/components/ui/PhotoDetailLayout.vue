<template>
  <div
    class="photo-detail-subject flex flex-col items-center gap-3 transition-transform duration-700 ease-[cubic-bezier(0.22,1,0.36,1)]"
    :class="
      detail
        ? 'max-md:-translate-y-[22vh] max-md:scale-75 md:-translate-x-[24vw] md:scale-90 md:-rotate-3'
        : ''
    "
    @click.self="emit('close')"
  >
    <slot />
    <div v-if="$slots.controls" class="flex flex-wrap items-center justify-center gap-3 text-sm">
      <slot name="controls" />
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
      class="photo-detail-side absolute max-md:inset-x-4 max-md:bottom-[4vh] max-md:h-[40vh] md:top-1/2 md:right-[5vw] md:h-[76vh] md:w-[38vw] md:-translate-y-1/2"
    >
      <slot name="side" />
    </div>
  </Transition>
</template>

<script setup lang="ts">
defineProps<{ detail?: boolean }>();
const emit = defineEmits<{ close: [] }>();
</script>
