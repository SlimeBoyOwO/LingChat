<template>
  <div>
    <div class="flex flex-wrap items-start gap-3">
      <div
        class="flex min-w-0 flex-1 flex-wrap gap-2"
        role="group"
        :aria-label="$t('settings.background.scene.title')"
      >
        <button
          v-for="category in [ALL_CATEGORY, ...categories]"
          :key="category"
          type="button"
          class="stage-chip max-w-full py-1.5"
          :aria-pressed="modelValue === category"
          :title="category"
          @click="$emit('update:modelValue', category)"
        >
          <component
            :is="category === VIRTUAL_CATEGORY ? Puzzle : Folder"
            :size="14"
            class="shrink-0"
          />
          <span class="truncate">{{
            category === ALL_CATEGORY
              ? $t("settings.background.scene.categoryAll")
              : category === ROOT_CATEGORY
                ? $t("settings.background.scene.moveToRoot")
                : category
          }}</span>
        </button>
      </div>
      <div class="flex shrink-0 flex-wrap items-center gap-2">
        <button
          type="button"
          class="stage-btn"
          :aria-expanded="showCreate"
          :disabled="busy"
          @click="openCreate"
        >
          <Plus :size="15" />
          {{ $t("settings.background.scene.categoryAdd") }}
        </button>
        <button
          v-if="
            modelValue !== ALL_CATEGORY &&
            modelValue !== VIRTUAL_CATEGORY &&
            modelValue !== ROOT_CATEGORY
          "
          type="button"
          class="stage-btn border-red-400/30 text-red-300 hover:bg-red-500/10 hover:text-red-200"
          :disabled="busy"
          @click="$emit('delete')"
        >
          <Trash2 :size="14" />
          {{ $t("settings.background.scene.categoryDelete") }}
        </button>
      </div>
    </div>
    <form
      v-if="showCreate"
      class="mt-3 flex flex-wrap items-center gap-2"
      @submit.prevent="$emit('create')"
    >
      <input
        ref="nameInput"
        :value="name"
        :placeholder="$t('settings.background.scene.categoryNamePlaceholder')"
        :aria-label="$t('settings.background.scene.categoryNamePlaceholder')"
        :disabled="busy"
        class="stage-field min-w-0 flex-1 py-2 sm:max-w-64"
        @input="$emit('update:name', ($event.target as HTMLInputElement).value)"
        @keydown.esc.prevent="closeCreate"
      />
      <button type="submit" :disabled="busy || !name.trim()" class="stage-btn-primary py-2">
        <LoaderCircle v-if="busy" :size="15" class="animate-spin" />
        {{ $t("settings.background.scene.categoryAdd") }}
      </button>
      <button
        type="button"
        :disabled="busy"
        class="stage-icon-btn"
        :aria-label="$t('common.cancel')"
        @click="closeCreate"
      >
        <X :size="18" />
      </button>
    </form>
  </div>
</template>

<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { Folder, Puzzle, Plus, Trash2, X, LoaderCircle } from "@lucide/vue";
import { ALL_CATEGORY, ROOT_CATEGORY, VIRTUAL_CATEGORY } from "@/constants/background-categories";

const props = defineProps<{
  modelValue: string;
  categories: string[];
  name: string;
  busy: boolean;
}>();
const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
  (e: "update:name", value: string): void;
  (e: "create"): void;
  (e: "delete"): void;
}>();
const showCreate = ref(false);
const nameInput = ref<HTMLInputElement | null>(null);
async function openCreate() {
  showCreate.value = !showCreate.value;
  if (showCreate.value) {
    await nextTick();
    nameInput.value?.focus();
  }
}
function closeCreate() {
  showCreate.value = false;
  emit("update:name", "");
}
// 父组件仅在创建成功后清空名字；失败时保留表单供用户修正。
watch(
  () => props.name,
  (name, previous) => {
    if (previous && !name) showCreate.value = false;
  },
);
</script>
