<template>
  <Teleport to="body">
    <Transition name="modal">
      <div
        v-if="visible"
        class="fixed inset-0 z-[10000] flex items-center justify-center bg-black/45 p-4 backdrop-blur-sm"
        @click="handleClose"
      >
        <div
          class="glass-stage flex h-[70dvh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-(--rule) bg-(--note) text-(--ink) shadow-2xl"
          @click.stop
        >
          <div
            class="flex shrink-0 items-center justify-between gap-3 border-b border-(--rule) px-5 py-4 sm:px-6"
          >
            <div class="flex min-w-0 items-center gap-3">
              <div
                class="grid size-10 shrink-0 place-items-center rounded-xl bg-(--slip) text-(--stage-accent)"
              >
                <BookOpen :size="20" />
              </div>
              <div class="min-w-0">
                <h2 class="text-lg font-semibold">
                  {{ $t("settings.asr.hotwordLibrary.picker.title") }}
                </h2>
                <p class="mt-0.5 text-xs text-(--muted) sm:text-sm">
                  {{ $t("settings.asr.hotwordLibrary.picker.selected", { count: picked.size }) }}
                </p>
              </div>
            </div>
            <button
              type="button"
              class="stage-icon-btn"
              :aria-label="$t('common.close')"
              @click="handleClose"
            >
              <X :size="18" />
            </button>
          </div>

          <div class="relative flex-1 overflow-y-auto p-5 sm:p-6">
            <div v-if="loading" class="flex h-full items-center justify-center">
              <div
                class="size-9 animate-spin rounded-full border-2 border-(--rule) border-t-(--stage-accent)"
              ></div>
            </div>
            <div v-else class="flex h-full flex-col">
              <div class="mb-3 flex items-center gap-2">
                <select
                  v-model="categoryFilter"
                  class="stage-field w-40 shrink-0 cursor-pointer py-2"
                >
                  <option value="all">
                    {{ $t("settings.asr.hotwordLibrary.picker.allCategories") }}
                  </option>
                  <option :value="CATEGORY_NONE">
                    {{ $t("settings.asr.hotwordLibrary.picker.uncategorized") }}
                  </option>
                  <option v-for="(name, index) in categories" :key="index" :value="String(index)">
                    {{ name }}
                  </option>
                </select>
                <input
                  v-model="search"
                  type="text"
                  class="stage-field min-w-0 flex-1 py-2"
                  :placeholder="$t('settings.asr.hotwordLibrary.picker.searchPlaceholder')"
                />
                <button
                  type="button"
                  class="stage-btn shrink-0"
                  :disabled="!canToggleAll"
                  @click="toggleAll"
                >
                  {{
                    allSelected
                      ? $t("settings.asr.hotwordLibrary.picker.clear")
                      : $t("settings.asr.hotwordLibrary.picker.selectAll")
                  }}
                </button>
              </div>

              <div class="min-h-0 flex-1 overflow-y-auto">
                <div
                  v-for="(row, index) in filtered"
                  :key="index"
                  class="flex items-center gap-3 rounded-lg px-3 py-2 transition-colors"
                  :class="row.existing ? 'opacity-50' : 'hover:bg-(--slip)'"
                >
                  <input
                    type="checkbox"
                    class="size-4 shrink-0 cursor-pointer accent-(--stage-accent) disabled:cursor-not-allowed"
                    :disabled="row.existing || (!picked.has(row.word) && availableSlots === 0)"
                    :checked="picked.has(row.word)"
                    @change="toggle(row.word)"
                  />
                  <span class="min-w-0 flex-1 truncate text-sm">{{ row.word.text }}</span>
                  <span class="w-8 shrink-0 text-right text-xs text-(--muted)">
                    {{ row.word.weight }}
                  </span>
                  <span v-if="row.existing" class="shrink-0 text-xs text-(--earned)">
                    {{ $t("settings.asr.hotwordLibrary.picker.existing") }}
                  </span>
                </div>

                <div v-if="filtered.length === 0" class="py-8 text-center text-sm text-(--muted)">
                  {{ $t("settings.asr.hotwordLibrary.picker.empty") }}
                </div>
              </div>
            </div>
          </div>

          <div
            class="flex shrink-0 items-center justify-between gap-3 border-t border-(--rule) px-5 py-3.5 sm:px-6"
          >
            <span class="flex flex-wrap items-center gap-x-2 text-sm text-(--muted)">
              <span>
                {{ $t("settings.asr.hotwordLibrary.picker.selected", { count: picked.size }) }}
              </span>
              <span v-if="availableSlots === 0" class="text-(--earned)">
                {{ $t("settings.asr.hotwordLibrary.picker.limitReached") }}
              </span>
              <span v-else>
                {{ $t("settings.asr.hotwordLibrary.picker.remaining", { count: availableSlots }) }}
              </span>
            </span>
            <div class="flex shrink-0 gap-2.5">
              <button type="button" class="stage-btn" @click="handleClose">
                {{ $t("settings.asr.hotwordLibrary.picker.cancel") }}
              </button>
              <button
                type="button"
                class="stage-btn-primary"
                :disabled="picked.size === 0 || loading || overCapacity"
                @click="confirm"
              >
                {{ $t("settings.asr.hotwordLibrary.picker.add") }}
              </button>
            </div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { BookOpen, X } from "@lucide/vue";

import { getHotwordLibrary, type LibraryWord, type RoleHotword } from "@/api/services/hotword";
import { CATEGORY_NONE } from "@/utils/hotwordLibrary";
import { useDialogStore } from "@/stores/modules/ui/dialog";

const props = defineProps<{
  visible: boolean;
  /** 宿主当前草稿里的词条：与其 trim 后 text 相同的库词条标「已存在」且不可勾选。 */
  existing: RoleHotword[];
  /** 宿主当前列表的条数上限：选择器按剩余额度拦截超额添加。 */
  capacity: number;
}>();
const emit = defineEmits<{ close: []; add: [words: LibraryWord[]] }>();

const { t } = useI18n();
const dialogStore = useDialogStore();

const loading = ref(false);
const categories = ref<string[]>([]);
const words = ref<LibraryWord[]>([]);
const search = ref("");
const categoryFilter = ref<string>("all");
const picked = ref(new Set<LibraryWord>());

/** 这里比较的是库词条与角色热词：角色热词按 trim 后的 `text` 唯一，不带分类维度。 */
const existingKeys = computed(() => new Set(props.existing.map((w) => w.text.trim())));

const filtered = computed(() => {
  const keyword = search.value.trim().toLowerCase();
  return words.value
    .map((word) => ({
      word,
      existing: existingKeys.value.has(word.text.trim()),
    }))
    .filter((row) => {
      const byCategory =
        categoryFilter.value === "all"
          ? true
          : row.word.category_index ===
            (categoryFilter.value === CATEGORY_NONE ? null : Number(categoryFilter.value));
      const bySearch = keyword === "" || row.word.text.toLowerCase().includes(keyword);
      return byCategory && bySearch;
    });
});

const selectable = computed(() => filtered.value.filter((row) => !row.existing));
const allSelected = computed(
  () => selectable.value.length > 0 && selectable.value.every((row) => picked.value.has(row.word)),
);

/** 草稿还能容纳的条数（不含当前已勾选，与批量导入的容量基数一致）。 */
const remaining = computed(() => Math.max(0, props.capacity - props.existing.length));
const availableSlots = computed(() => Math.max(0, remaining.value - picked.value.size));
const overCapacity = computed(() => picked.value.size > remaining.value);
/** 全选只在「当前过滤结果里尚未勾选的那些能全部装下」时可用；已全选时始终允许清空。 */
const canToggleAll = computed(() => {
  if (selectable.value.length === 0) return false;
  if (allSelected.value) return true;
  const unpicked = selectable.value.filter((row) => !picked.value.has(row.word)).length;
  return unpicked <= availableSlots.value;
});

const toggle = (word: LibraryWord) => {
  const next = new Set(picked.value);
  if (next.has(word)) next.delete(word);
  else if (availableSlots.value > 0) next.add(word);
  else return;
  picked.value = next;
};

/** 全选 / 清空只作用于当前过滤结果里可勾选的词条。 */
const toggleAll = () => {
  if (!canToggleAll.value) return;
  const next = new Set(picked.value);
  for (const row of selectable.value) {
    if (allSelected.value) next.delete(row.word);
    else next.add(row.word);
  }
  picked.value = next;
};

watch(
  () => props.visible,
  async (visible) => {
    if (!visible) return;
    loading.value = true;
    search.value = "";
    categoryFilter.value = "all";
    picked.value = new Set();
    try {
      const lib = await getHotwordLibrary();
      categories.value = lib.categories;
      words.value = lib.words;
    } catch (e) {
      console.error("[HotwordLibraryPicker] 读取热词库失败:", e);
      // 先关选择器再弹提示：选择器是自带全屏遮罩的 fixed 层，留着会盖住 AppDialog
      emit("close");
      await dialogStore.alert(t("settings.asr.hotwordLibrary.dialog.loadFailed"));
    } finally {
      loading.value = false;
    }
  },
);

const handleClose = () => emit("close");

/** 确认：拷贝一份交给宿主，库中后续改动不回传。 */
const confirm = () => {
  if (picked.value.size === 0 || overCapacity.value) return;
  emit(
    "add",
    [...picked.value].map((w) => ({ ...w })),
  );
  emit("close");
};
</script>

<style scoped>
/* 与 GlobalHotwordDialog / HotwordLibraryDialog 同款进出场（scoped，故必须各文件自带一份） */
.modal-enter-active,
.modal-leave-active {
  transition: all 0.4s cubic-bezier(0.16, 1, 0.3, 1);
}
.modal-enter-from,
.modal-leave-to {
  opacity: 0;
  transform: scale(0.95) translateY(10px);
}
</style>
