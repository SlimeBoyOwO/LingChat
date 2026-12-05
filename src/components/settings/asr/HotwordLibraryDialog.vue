<template>
  <Teleport to="body">
    <Transition name="modal">
      <div
        v-if="visible"
        class="fixed inset-0 z-[10000] flex items-center justify-center bg-black/45 p-4 backdrop-blur-sm"
        @click="handleClose"
      >
        <div
          class="glass-stage flex h-[85dvh] w-full max-w-[1040px] flex-col overflow-hidden rounded-2xl border border-(--rule) bg-(--note) text-(--ink) shadow-2xl"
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
                  {{ $t("settings.asr.hotwordLibrary.dialog.title") }}
                </h2>
                <p class="mt-0.5 text-xs text-(--muted) sm:text-sm">
                  {{ $t("settings.asr.hotwordLibrary.dialog.subtitle") }}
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

            <div v-else class="flex h-full min-h-0 flex-col gap-4 md:flex-row">
              <aside
                class="flex max-h-[38dvh] w-full shrink-0 flex-col rounded-xl border border-(--rule) bg-(--slip) md:max-h-none md:w-56"
              >
                <ul class="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-2">
                  <li>
                    <button
                      type="button"
                      class="flex w-full items-center justify-between gap-2 rounded-lg px-3 py-2 text-left text-sm transition-colors"
                      :class="
                        selected === 'all'
                          ? 'bg-white/10 font-semibold text-(--stage-accent)'
                          : 'text-(--muted) hover:text-(--ink)'
                      "
                      @click="selected = 'all'"
                    >
                      {{ $t("settings.asr.hotwordLibrary.dialog.categories.all") }}
                      <span class="text-xs font-normal text-(--muted)">
                        {{ countWords(draft, "all") }}
                      </span>
                    </button>
                  </li>
                  <li>
                    <button
                      type="button"
                      class="flex w-full items-center justify-between gap-2 rounded-lg px-3 py-2 text-left text-sm transition-colors"
                      :class="
                        selected === 'none'
                          ? 'bg-white/10 font-semibold text-(--stage-accent)'
                          : 'text-(--muted) hover:text-(--ink)'
                      "
                      @click="selected = 'none'"
                    >
                      {{ $t("settings.asr.hotwordLibrary.dialog.categories.uncategorized") }}
                      <span class="text-xs font-normal text-(--muted)">
                        {{ countWords(draft, "none") }}
                      </span>
                    </button>
                  </li>
                  <li
                    v-for="(name, index) in draft.categories"
                    :key="index"
                    class="group flex items-center gap-1 rounded-lg pe-1"
                    :class="{ 'bg-white/10': selected === index }"
                  >
                    <input
                      :id="`hotword-category-${index}`"
                      v-model="draft.categories[index]"
                      type="text"
                      class="min-w-0 flex-1 rounded-lg border bg-transparent px-3 py-2 text-sm text-(--ink) transition-colors outline-none placeholder:text-(--muted) focus:border-(--stage-accent)/70"
                      :class="
                        invalidCategory === index ? 'border-red-400/60' : 'border-transparent'
                      "
                      :placeholder="
                        $t('settings.asr.hotwordLibrary.dialog.categories.namePlaceholder')
                      "
                      @click="selected = index"
                      @change="commitCategoryName(index)"
                    />
                    <span class="w-6 shrink-0 text-right text-xs text-(--muted)">
                      {{ countWords(draft, index) }}
                    </span>
                    <button
                      type="button"
                      :title="$t('settings.asr.hotwordLibrary.dialog.categories.delete')"
                      :aria-label="$t('settings.asr.hotwordLibrary.dialog.categories.delete')"
                      class="stage-icon-btn size-6 opacity-0 group-hover:opacity-100 hover:bg-red-400/15 hover:text-red-300 focus-visible:opacity-100"
                      @click="deleteCategory(index)"
                    >
                      <X :size="13" />
                    </button>
                  </li>
                </ul>
                <!-- 超限时后端整表拒绝，保存只会提示失败 -->
                <p
                  v-if="tooManyCategories"
                  class="mx-2 mb-2 rounded-lg bg-red-400/15 px-3 py-2 text-xs text-red-300"
                >
                  {{
                    $t("settings.asr.hotwordLibrary.dialog.validation.tooManyCategories", {
                      count: draft.categories.length,
                      max: MAX_LIBRARY_CATEGORIES,
                    })
                  }}
                </p>
                <button
                  type="button"
                  class="m-2 inline-flex items-center justify-center gap-1 rounded-lg border border-dashed border-(--rule) px-3 py-2 text-xs text-(--muted) transition-colors hover:border-(--stage-accent)/50 hover:text-(--ink)"
                  @click="addCategory"
                >
                  <Plus :size="13" />
                  {{ $t("settings.asr.hotwordLibrary.dialog.categories.new") }}
                </button>
              </aside>

              <div class="flex min-w-0 flex-1 flex-col">
                <div class="mb-3 flex flex-wrap items-center gap-2">
                  <input
                    v-model="search"
                    type="text"
                    class="stage-field w-full min-w-0 flex-none py-2 md:w-auto md:flex-1"
                    :placeholder="$t('settings.asr.hotwordLibrary.dialog.words.searchPlaceholder')"
                  />
                  <template v-if="batchMode">
                    <button
                      type="button"
                      class="stage-btn shrink-0"
                      :disabled="visibleWords.length === 0"
                      @click="toggleAll"
                    >
                      {{
                        allSelected
                          ? $t("settings.hotwordBatch.clearSelection")
                          : $t("settings.hotwordBatch.selectAll")
                      }}
                    </button>
                    <button
                      type="button"
                      class="stage-btn shrink-0 border-red-400/40 text-red-300 hover:bg-red-400/15 hover:text-red-200"
                      :disabled="selectedCount === 0"
                      @click="deleteSelected"
                    >
                      {{ $t("settings.hotwordBatch.deleteSelected", { count: selectedCount }) }}
                    </button>
                    <button type="button" class="stage-btn shrink-0" @click="toggleBatchMode">
                      {{ $t("settings.hotwordBatch.exit") }}
                    </button>
                  </template>
                  <template v-else>
                    <button type="button" class="stage-btn shrink-0" @click="showImport = true">
                      {{ $t("settings.hotwordImport.entry") }}
                    </button>
                    <button type="button" class="stage-btn-primary shrink-0" @click="addWord">
                      <Plus :size="15" />
                      {{ $t("settings.asr.hotwordLibrary.dialog.words.add") }}
                    </button>
                    <button
                      v-if="draft.words.length > 0"
                      type="button"
                      class="stage-btn shrink-0"
                      @click="toggleBatchMode"
                    >
                      {{ $t("settings.hotwordBatch.entry") }}
                    </button>
                  </template>
                </div>

                <p
                  v-if="tooManyWords"
                  class="mb-2 rounded-lg bg-red-400/15 px-3 py-2 text-xs text-red-300"
                >
                  {{
                    $t("settings.asr.hotwordLibrary.dialog.validation.tooManyWords", {
                      count: draft.words.length,
                      max: MAX_LIBRARY_ROWS,
                    })
                  }}
                </p>

                <div
                  v-if="visibleWords.length > 0"
                  class="mb-1 hidden items-center gap-2 text-[13px] text-(--muted) md:flex"
                >
                  <span v-if="batchMode" class="size-4 shrink-0"></span>
                  <span class="flex-1">{{ $t("settings.characterInfo.hotword.colText") }}</span>
                  <span class="w-32 shrink-0">
                    {{ $t("settings.asr.hotwordLibrary.dialog.words.colCategory") }}
                  </span>
                  <span class="w-24 shrink-0">
                    {{ $t("settings.characterInfo.hotword.colWeight") }}
                  </span>
                  <span class="w-7 shrink-0"></span>
                </div>

                <div class="min-h-0 flex-1 overflow-y-auto">
                  <div v-for="word in visibleWords" :key="draft.words.indexOf(word)" class="mb-1.5">
                    <div class="flex flex-wrap items-center gap-2">
                      <input
                        v-if="batchMode"
                        type="checkbox"
                        class="size-4 shrink-0 cursor-pointer accent-(--stage-accent)"
                        :checked="checkedWords.has(word)"
                        @change="toggleRow(word)"
                      />
                      <input
                        v-model="word.text"
                        type="text"
                        class="stage-field w-full min-w-0 flex-none py-2 md:w-auto md:flex-1"
                        :class="{ 'border-red-400/60': isHotwordTextOverlong(word.text) }"
                        @change="commitWordText(word)"
                      />
                      <select
                        :value="indexToFilter(word.category_index)"
                        class="stage-field min-w-0 flex-1 cursor-pointer px-2 py-2 md:w-32 md:flex-none"
                        @change="
                          word.category_index = filterToIndex(
                            ($event.target as HTMLSelectElement).value,
                          )
                        "
                      >
                        <option v-for="opt in categoryOptions" :key="opt.value" :value="opt.value">
                          {{ opt.label }}
                        </option>
                      </select>
                      <select
                        v-model.number="word.weight"
                        class="stage-field min-w-0 flex-1 cursor-pointer px-2 py-2 md:w-24 md:flex-none"
                        @change="clampWordWeight(word)"
                      >
                        <option v-for="w in HOTWORD_WEIGHT_OPTIONS" :key="w" :value="w">
                          {{ weightLabel(w) }}
                        </option>
                      </select>
                      <button
                        type="button"
                        :title="$t('settings.characterInfo.hotword.delete')"
                        :aria-label="$t('settings.characterInfo.hotword.delete')"
                        class="stage-icon-btn size-7 hover:bg-red-400/15 hover:text-red-300"
                        @click="removeWord(word)"
                      >
                        <X :size="14" />
                      </button>
                    </div>
                    <!-- 超长条目会被后端整表拒绝；字符数和片段数的提示分开显示 -->
                    <p
                      v-if="hotwordLimitKind(word.text) !== 'ok'"
                      class="mt-1 text-xs text-red-300"
                    >
                      {{
                        hotwordLimitKind(word.text) === "segments"
                          ? $t("settings.characterInfo.hotword.tooLongSegments", {
                              count: hotwordSegmentCount(word.text),
                              max: MAX_HOTWORD_SEGMENTS,
                            })
                          : $t("settings.characterInfo.hotword.tooLongChars", {
                              count: hotwordCharCount(word.text),
                              max: MAX_HOTWORD_CHARS,
                            })
                      }}
                    </p>
                  </div>

                  <div
                    v-if="visibleWords.length === 0"
                    class="py-8 text-center text-sm text-(--muted)"
                  >
                    {{ $t("settings.asr.hotwordLibrary.dialog.words.empty") }}
                  </div>
                </div>

                <p class="mt-2 shrink-0 text-xs leading-relaxed text-(--muted)">
                  {{ $t("settings.asr.hotwordLibrary.dialog.words.hint") }}
                </p>
              </div>
            </div>
          </div>

          <div
            class="flex shrink-0 flex-wrap items-center justify-between gap-3 border-t border-(--rule) px-5 py-3.5 sm:px-6"
          >
            <span class="min-w-0 truncate text-sm text-(--muted)">
              {{
                $t("settings.asr.hotwordLibrary.dialog.footer.count", {
                  count: draft.words.length,
                  categories: draft.categories.length,
                  max: MAX_LIBRARY_ROWS,
                })
              }}
            </span>
            <div class="flex gap-2.5">
              <button type="button" class="stage-btn" @click="handleClose">
                {{ $t("settings.asr.hotwordLibrary.dialog.footer.cancel") }}
              </button>
              <button
                type="button"
                class="stage-btn-primary"
                :disabled="saving || loading"
                @click="save"
              >
                <span
                  v-if="saving"
                  class="size-3.5 animate-spin rounded-full border-2 border-current border-t-transparent"
                ></span>
                {{
                  saving
                    ? $t("settings.asr.hotwordLibrary.dialog.footer.saving")
                    : $t("settings.asr.hotwordLibrary.dialog.footer.save")
                }}
              </button>
            </div>
          </div>
        </div>

        <!-- 导入面板放在宿主 visible 容器内：关闭词库时随宿主卸载并被重置；
             取消导入只是 showImport 置 false，宿主打开期间粘贴内容保留 -->
        <HotwordImportDialog
          :visible="showImport"
          :existing="draft.words"
          :capacity="MAX_LIBRARY_ROWS"
          :categories="draft.categories"
          :default-category-index="importDefaultCategory"
          :on-save="saveImportedWords"
          @close="showImport = false"
        />
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { BookOpen, Plus, X } from "@lucide/vue";

import {
  MAX_HOTWORD_CHARS,
  MAX_HOTWORD_SEGMENTS,
  MAX_LIBRARY_CATEGORIES,
  MAX_LIBRARY_ROWS,
  getHotwordLibrary,
  hotwordCharCount,
  hotwordLimitKind,
  hotwordSegmentCount,
  isHotwordTextOverlong,
  saveHotwordLibrary,
  type LibraryWord,
} from "@/api/services/hotword";
import HotwordImportDialog from "@/components/settings/asr/HotwordImportDialog.vue";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useUIStore } from "@/stores/modules/ui/ui";
import {
  CATEGORY_NONE,
  countWords,
  filterToIndex,
  indexToFilter,
  isCategoryNameValid,
  libraryRowKey,
  removeCategory,
  type CategoryFilter,
  type LibraryDraft,
} from "@/utils/hotwordLibrary";
import {
  HOTWORD_DEFAULT_WEIGHT,
  HOTWORD_WEIGHT_OPTIONS,
  clampRowWeight,
  commitRowText,
  dedupeRows,
} from "@/utils/hotwordRows";
import type { ImportRow } from "@/utils/hotwordImport";

const props = defineProps<{ visible: boolean }>();
const emit = defineEmits<{ close: [] }>();

const { t } = useI18n();
const dialogStore = useDialogStore();
const uiStore = useUIStore();

const loading = ref(false);
const saving = ref(false);
const draft = ref<LibraryDraft>({ categories: [], words: [] });
const selected = ref<CategoryFilter>("all");
const search = ref("");
/** 保存前校验失败时高亮的分类下标（就地标红并定位）。 */
const invalidCategory = ref<number | null>(null);
const showImport = ref(false);

/** 导入时的目标分类默认跟随左栏当前选中项；“全部”和“未分类”都映射为未分类。 */
const importDefaultCategory = computed(() =>
  typeof selected.value === "number" ? selected.value : null,
);

watch(
  () => props.visible,
  async (visible) => {
    if (!visible) {
      showImport.value = false;
      batchMode.value = false;
      checkedWords.clear();
      return;
    }
    loading.value = true;
    invalidCategory.value = null;
    selected.value = "all";
    search.value = "";
    try {
      // 保存是整表替换，读失败必须禁止进入，否则空草稿保存会清空整个词库
      draft.value = await getHotwordLibrary();
    } catch (e) {
      console.error("[HotwordLibraryDialog] 读取热词库失败:", e);
      await dialogStore.alert(t("settings.asr.hotwordLibrary.dialog.loadFailed"));
      emit("close");
    } finally {
      loading.value = false;
    }
  },
);

/** 持有原数组引用，行内编辑才写回草稿。 */
const visibleWords = computed(() => {
  const keyword = search.value.trim().toLowerCase();
  return draft.value.words.filter((w) => {
    const byCategory =
      selected.value === "all"
        ? true
        : w.category_index === (selected.value === "none" ? null : selected.value);
    const bySearch = keyword === "" || w.text.toLowerCase().includes(keyword);
    return byCategory && bySearch;
  });
});

/** 批量删除模式（删除只作用于草稿）。 */
const batchMode = ref(false);
const checkedWords = reactive(new Set<LibraryWord>());

/** 计数按整个词库算：被筛选隐藏的已选词条也会一起删除，按钮上的数字才不会误导。 */
const selectedCount = computed(() =>
  draft.value.words.reduce((count, word) => (checkedWords.has(word) ? count + 1 : count), 0),
);
/** 全选只作用于当前筛选结果（与选择器同口径）。 */
const allSelected = computed(
  () => visibleWords.value.length > 0 && visibleWords.value.every((word) => checkedWords.has(word)),
);

const toggleRow = (word: LibraryWord) => {
  if (checkedWords.has(word)) checkedWords.delete(word);
  else checkedWords.add(word);
};

const toggleAll = () => {
  if (allSelected.value) {
    for (const word of visibleWords.value) checkedWords.delete(word);
  } else {
    for (const word of visibleWords.value) checkedWords.add(word);
  }
};

const toggleBatchMode = () => {
  batchMode.value = !batchMode.value;
  if (!batchMode.value) checkedWords.clear();
};

const deleteSelected = () => {
  if (selectedCount.value === 0) return;
  draft.value.words = draft.value.words.filter((word) => !checkedWords.has(word));
  checkedWords.clear();
  batchMode.value = false;
};

const tooManyWords = computed(() => draft.value.words.length > MAX_LIBRARY_ROWS);
const tooManyCategories = computed(() => draft.value.categories.length > MAX_LIBRARY_CATEGORIES);

/** 分类下拉的选项：未分类 + 全部分类（值用 `CATEGORY_NONE` / 下标字符串）。 */
const categoryOptions = computed(() => [
  { value: CATEGORY_NONE, label: t("settings.asr.hotwordLibrary.dialog.categories.uncategorized") },
  ...draft.value.categories.map((name, index) => ({
    value: String(index),
    label: name.trim() === "" ? t("settings.asr.hotwordLibrary.dialog.categories.unnamed") : name,
  })),
]);

/** 新建分类：追加空白名行并聚焦输入（末尾追加 ⇒ 已有下标不动，天然安全）。 */
const addCategory = async () => {
  draft.value.categories.push("");
  const index = draft.value.categories.length - 1;
  selected.value = index;
  await nextTick();
  document.getElementById(`hotword-category-${index}`)?.focus();
};

const deleteCategory = async (index: number) => {
  const count = countWords(draft.value, index);
  const confirmed = await dialogStore.confirm(
    t("settings.asr.hotwordLibrary.dialog.categories.deleteConfirm", { count }),
  );
  if (!confirmed) return;
  removeCategory(draft.value, index);
  selected.value = "all";
  invalidCategory.value = null;
};

/** 行内重命名：失焦时 trim（与 DB 的 UNIQUE(name) BINARY 口径一致）。 */
const commitCategoryName = (index: number) => {
  draft.value.categories[index] = draft.value.categories[index].trim();
  invalidCategory.value = null;
};

const addWord = () => {
  // 清空搜索，否则新空行会被过滤掉，看起来像按钮没反应
  search.value = "";
  draft.value.words.push({
    category_index: typeof selected.value === "number" ? selected.value : null,
    text: "",
    weight: HOTWORD_DEFAULT_WEIGHT,
  });
};

const removeWord = (word: LibraryWord) => {
  const index = draft.value.words.indexOf(word);
  if (index !== -1) draft.value.words.splice(index, 1);
};

const commitWordText = (word: LibraryWord) => commitRowText(draft.value.words, word, libraryRowKey);
const clampWordWeight = (word: LibraryWord) => clampRowWeight(word);

/** 档位标签：50 是「超级热词」（厂商口径），其余显示数字。 */
const weightLabel = (w: number) =>
  w === 50 ? t("settings.characterInfo.hotword.weight.super") : String(w);

/** 分类名各问题对应的提示文案；未知原因兜底 `checkForm`。 */
const categoryNameErrorKeys: Record<string, string> = {
  empty: "settings.asr.hotwordLibrary.dialog.validation.emptyName",
  tooLong: "settings.asr.hotwordLibrary.dialog.validation.nameTooLong",
  duplicate: "settings.asr.hotwordLibrary.dialog.validation.duplicateName",
};

/** 批量导入保存：整库落盘成功后才写回草稿；失败时宿主草稿不变。 */
const saveImportedWords = async (rows: ImportRow[], categoryIndex: number | null) => {
  for (let i = 0; i < draft.value.categories.length; i += 1) {
    const reason = isCategoryNameValid(draft.value, i);
    if (reason === "ok") continue;
    invalidCategory.value = i;
    const key =
      categoryNameErrorKeys[reason] ?? "settings.asr.hotwordLibrary.dialog.validation.checkForm";
    throw new Error(t(key));
  }

  const before = draft.value.words.length;
  const next = draft.value.words.map((word) => ({ ...word }));
  for (const row of rows) {
    next.push({
      category_index: categoryIndex,
      text: row.text,
      weight: row.weight,
    });
  }
  dedupeRows(next, libraryRowKey);
  // 与已有词条合并的行不新增条目，只更新权重，通知按实际新增数计
  const added = next.length - before;

  await saveHotwordLibrary(draft.value.categories, next);
  draft.value.words = next;
  search.value = "";
  selected.value = categoryIndex === null ? "none" : categoryIndex;
  uiStore.showNotification({
    type: "success",
    title: t("settings.hotwordImport.notification.libraryTitle", { count: added }),
    message: t("settings.hotwordImport.notification.scopeLibrary"),
    skipTipsCheck: true,
  });
};

const save = async () => {
  // 前端先拦分类名问题，否则后端整库回滚只回一句「保存失败」，用户定位不到行
  for (let i = 0; i < draft.value.categories.length; i += 1) {
    const reason = isCategoryNameValid(draft.value, i);
    if (reason === "ok") continue;
    invalidCategory.value = i;
    const key =
      categoryNameErrorKeys[reason] ?? "settings.asr.hotwordLibrary.dialog.validation.checkForm";
    await dialogStore.alert(t(key));
    return;
  }

  saving.value = true;
  try {
    await saveHotwordLibrary(draft.value.categories, draft.value.words);
    // 无需刷新任何缓存：选择器每次打开现读，识别链路不读库
    emit("close");
  } catch (e) {
    console.error("[HotwordLibraryDialog] 保存热词库失败:", e);
    await dialogStore.alert(t("settings.asr.hotwordLibrary.dialog.saveFailed"));
  } finally {
    saving.value = false;
  }
};

const handleClose = () => emit("close");
</script>

<style scoped>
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
