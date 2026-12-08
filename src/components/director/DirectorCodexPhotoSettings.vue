<template>
  <fieldset :disabled="disabled" class="grid grid-cols-2 gap-2">
    <label class="min-w-0">
      <span class="text-[0.64rem] text-white/40">{{ $t("imageGeneration.codexPhoto.quality") }}</span>
      <select v-model="quality" :class="control">
        <option :value="null">{{ $t("imageGeneration.codexPhoto.inherit") }}</option>
        <option v-for="value in qualities" :key="value" :value="value">
          {{ $t(`imageGeneration.codexPhoto.${value}`) }}
        </option>
      </select>
    </label>
    <label class="min-w-0">
      <span class="text-[0.64rem] text-white/40">{{ $t("imageGeneration.codexPhoto.resolution") }}</span>
      <select v-model="resolution" :class="control">
        <option value="">{{ $t("imageGeneration.codexPhoto.inherit") }}</option>
        <option value="auto">{{ $t("imageGeneration.codexPhoto.auto") }}</option>
        <option v-for="size in sizes" :key="size" :value="size">{{ size.replace("x", " × ") }}</option>
        <option value="custom" :disabled="fixedSize">{{ $t("imageGeneration.codexPhoto.custom") }}</option>
      </select>
    </label>
    <label v-if="resolution === 'custom'" class="col-span-2 min-w-0">
      <span class="text-[0.64rem] text-white/40">{{ $t("imageGeneration.codexPhoto.customResolution") }}</span>
      <input
        v-model="customSize"
        :class="control"
        :disabled="fixedSize"
        placeholder="1536×864"
        @change="saveCustomSize"
        @keydown.enter.prevent="saveCustomSize"
      />
    </label>
    <label class="min-w-0">
      <span class="text-[0.64rem] text-white/40">{{ $t("imageGeneration.codexPhoto.background") }}</span>
      <select v-model="background" :class="control">
        <option value="auto">{{ $t("imageGeneration.codexPhoto.auto") }}</option>
        <option value="opaque">{{ $t("imageGeneration.codexPhoto.opaque") }}</option>
        <option value="transparent" :disabled="!transparentSupported">
          {{ $t("imageGeneration.codexPhoto.transparent") }}
        </option>
      </select>
    </label>
    <label class="min-w-0">
      <span class="text-[0.64rem] text-white/40">{{ $t("imageGeneration.codexPhoto.timeout") }}</span>
      <select v-model="timeout" :class="control">
        <option :value="null">{{ $t("imageGeneration.codexPhoto.inherit") }}</option>
        <option v-if="timeout !== null && !timeouts.includes(timeout)" :value="timeout">
          {{ $t("imageGeneration.codexPhoto.seconds", { n: timeout }) }}
        </option>
        <option v-for="value in timeouts" :key="value" :value="value">
          {{ $t("imageGeneration.codexPhoto.seconds", { n: value }) }}
        </option>
      </select>
    </label>
  </fieldset>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { CodexPhotographySettings } from "@/api/services/image-generation";

const props = defineProps<{
  settings: CodexPhotographySettings;
  model: string;
  disabled: boolean;
}>();
const emit = defineEmits<{
  change: [settings: Partial<CodexPhotographySettings>];
}>();

const control =
  "mt-0.5 block w-full min-w-0 rounded-md border border-white/10 bg-black/25 px-2 py-1 text-white/80 outline-none focus:border-white/25 disabled:opacity-45";
const qualities = ["auto", "low", "medium", "high"] as const;
const timeouts = [60, 180, 300, 600, 900];
const standardSizes = ["1024x1024", "1024x1536", "1536x1024"];
const flexibleSizes = ["864x1536", "1536x864", "1152x2048", "2048x1152", "2048x2048"];
const fixedSize = computed(() => /^(?:gpt-image-1(?:[.-]|$)|chatgpt-image-latest$)/.test(props.model));
const transparentSupported = computed(() => !/^gpt-image-2(?:-|$)/.test(props.model));
const sizes = computed(() => (fixedSize.value ? standardSizes : [...standardSizes, ...flexibleSizes]));
const editingCustom = ref(false);
const customSize = ref(props.settings.size);

const quality = computed<CodexPhotographySettings["quality"]>({
  get: () => props.settings.quality,
  set: (quality) => emit("change", { quality }),
});
const background = computed<CodexPhotographySettings["background"]>({
  get: () => props.settings.background,
  set: (background) => emit("change", { background }),
});
const timeout = computed<CodexPhotographySettings["timeout_secs"]>({
  get: () => props.settings.timeout_secs,
  set: (timeout_secs) => emit("change", { timeout_secs }),
});
const resolution = computed({
  get() {
    const { size } = props.settings;
    return editingCustom.value || (size && size !== "auto" && !sizes.value.includes(size))
      ? "custom"
      : size;
  },
  set(size: string) {
    editingCustom.value = size === "custom";
    if (editingCustom.value) {
      customSize.value = sizes.value.includes(props.settings.size) ? props.settings.size : "";
    } else if (size !== props.settings.size) {
      emit("change", { size });
    }
  },
});
watch(
  () => props.settings.size,
  (size) => {
    editingCustom.value = false;
    customSize.value = size;
  },
);

function saveCustomSize() {
  const size = customSize.value.trim();
  if (props.disabled || fixedSize.value || !size || size === props.settings.size) return;
  emit("change", { size });
}
</script>
