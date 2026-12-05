<template>
  <Teleport to="body">
    <Transition name="modal">
      <div
        v-if="visible"
        class="fixed inset-0 z-[10001] flex items-center justify-center bg-black/45 p-2 backdrop-blur-sm sm:p-4"
        @click="handleClose"
      >
        <div
          class="glass-stage flex h-[95dvh] w-full max-w-[960px] flex-col overflow-hidden rounded-2xl border border-(--rule) bg-(--note) text-(--ink) shadow-2xl sm:h-[85dvh]"
          @click.stop
        >
          <div
            class="flex shrink-0 items-center justify-between gap-3 border-b border-(--rule) px-4 py-4 sm:px-6"
          >
            <div class="flex min-w-0 items-center gap-3">
              <div
                class="grid size-10 shrink-0 place-items-center rounded-xl bg-(--slip) text-(--stage-accent)"
              >
                <Download :size="20" />
              </div>
              <div class="min-w-0">
                <h2 class="text-lg font-semibold">
                  {{ $t("settings.hotwordImport.dialog.title") }}
                </h2>
                <p class="mt-0.5 text-xs text-(--muted) sm:text-sm">
                  {{ $t("settings.hotwordImport.dialog.subtitle") }}
                </p>
              </div>
            </div>
            <button
              type="button"
              class="stage-icon-btn disabled:pointer-events-none disabled:opacity-40"
              :aria-label="$t('common.close')"
              :disabled="saving"
              @click="handleClose"
            >
              <X :size="18" />
            </button>
          </div>

          <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4 sm:p-6">
            <textarea
              v-model="text"
              class="stage-field min-h-[140px] flex-1 resize-none p-3 text-[13px] leading-relaxed"
              :placeholder="$t('settings.hotwordImport.dialog.placeholder')"
              :disabled="saving"
              spellcheck="false"
              autocomplete="off"
            ></textarea>

            <div
              class="flex min-h-7 shrink-0 flex-wrap items-center gap-x-3 gap-y-1 text-xs sm:text-[13px]"
            >
              <span :class="review.invalidCount > 0 ? 'text-red-300' : 'text-(--muted)'">
                {{
                  review.invalidCount > 0
                    ? $t("settings.hotwordImport.dialog.invalidCount", {
                        count: review.invalidCount,
                      })
                    : $t("settings.hotwordImport.dialog.noInvalid")
                }}
              </span>
              <span v-if="review.overCapacityCount > 0" class="text-(--earned)">
                {{
                  $t("settings.hotwordImport.dialog.overCapacityCount", {
                    count: review.overCapacityCount,
                  })
                }}
              </span>
              <span v-if="listOverLimit" class="text-(--earned)">
                {{ $t("settings.hotwordImport.dialog.listOverLimit") }}
              </span>
            </div>

            <!-- 保存被拒后才展开的异常明细 -->
            <div
              v-if="showDetails && review.details.length > 0"
              class="max-h-44 shrink-0 space-y-1 overflow-y-auto p-1"
            >
              <div
                v-for="(detail, index) in visibleDetails"
                :key="`${detail.kind}-${detail.line}-${detail.reason}-${index}`"
                class="rounded-lg bg-red-400/15 px-2.5 py-1.5 text-xs"
              >
                <div class="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                  <span class="shrink-0 text-red-300/70">
                    {{ $t("settings.hotwordImport.dialog.line", { line: detail.line }) }}
                  </span>
                  <span class="min-w-0 flex-1 break-all">{{ detail.text }}</span>
                  <span v-if="detailWeightValue(detail) !== ''" class="shrink-0 text-(--muted)">
                    {{ detailWeightText(detail) }}
                  </span>
                </div>
                <p class="mt-0.5 text-red-300">{{ detailReason(detail) }}</p>
              </div>
              <p v-if="extraDetailCount > 0" class="px-1 text-[11px] text-(--muted)">
                {{ $t("settings.hotwordImport.dialog.more", { count: extraDetailCount }) }}
              </p>
            </div>

            <p v-if="saveError" class="shrink-0 text-xs text-red-300">{{ saveError }}</p>

            <div v-if="showCategory" class="flex shrink-0 flex-wrap items-end gap-3">
              <label class="min-w-0 flex-1">
                <span class="mb-1.5 flex items-center gap-1.5 text-xs text-(--muted)">
                  {{ $t("settings.hotwordImport.dialog.targetCategory") }}
                  <span class="rounded bg-(--slip) px-1.5 py-0.5 text-[10px]">
                    {{ $t("settings.hotwordImport.dialog.libraryOnly") }}
                  </span>
                </span>
                <select
                  v-model="categoryValue"
                  class="stage-field cursor-pointer py-2"
                  :disabled="saving"
                >
                  <option v-for="opt in categoryOptions" :key="opt.value" :value="opt.value">
                    {{ opt.label }}
                  </option>
                </select>
              </label>
            </div>

            <div class="shrink-0 space-y-1 text-xs leading-relaxed text-(--muted)">
              <p>{{ $t("settings.hotwordImport.dialog.appendHint") }}</p>
              <p>
                {{
                  showCategory
                    ? $t("settings.hotwordImport.dialog.duplicateCategoryHint")
                    : $t("settings.hotwordImport.dialog.saveScopeHint")
                }}
              </p>
            </div>
          </div>

          <div
            class="flex shrink-0 justify-end gap-2.5 border-t border-(--rule) px-4 py-3.5 sm:px-6"
          >
            <button type="button" class="stage-btn" :disabled="saving" @click="handleClose">
              {{ $t("settings.hotwordImport.dialog.cancel") }}
            </button>
            <button
              type="button"
              class="stage-btn-primary"
              :disabled="saving || text.trim() === ''"
              @click="handleSave"
            >
              <span
                v-if="saving"
                class="size-3.5 animate-spin rounded-full border-2 border-current border-t-transparent"
              ></span>
              <Check v-else :size="15" />
              {{
                saving
                  ? $t("settings.hotwordImport.dialog.saving")
                  : $t("settings.hotwordImport.dialog.save")
              }}
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Check, Download, X } from "@lucide/vue";

import {
  MAX_HOTWORD_CHARS,
  MAX_HOTWORD_SEGMENTS,
  hotwordCharCount,
  hotwordSegmentCount,
} from "@/api/services/hotword";
import { CATEGORY_NONE } from "@/utils/hotwordLibrary";
import { parseHotwordImport, type ImportDetail, type ImportRow } from "@/utils/hotwordImport";

const props = defineProps<{
  visible: boolean;
  existing: { text: string; category_index?: number | null }[];
  capacity: number;
  /** 仅词库上下文传入；角色/全局不传，目标分类控件隐藏。 */
  categories?: string[];
  defaultCategoryIndex?: number | null;
  /** 由宿主实现：追加到草稿并保存；抛错时面板保持打开并显示错误。 */
  onSave: (rows: ImportRow[], categoryIndex: number | null) => Promise<void>;
}>();

const emit = defineEmits<{ close: [] }>();

const { t } = useI18n();

const text = ref("");
const categoryIndex = ref<number | null>(null);
const showDetails = ref(false);
const saving = ref(false);
const saveError = ref("");

const review = computed(() =>
  parseHotwordImport(
    text.value,
    props.existing,
    props.capacity,
    props.categories === undefined ? undefined : categoryIndex.value,
  ),
);

/** 当前草稿本身已超容量：连只导入重复词也不允许保存。 */
const listOverLimit = computed(() => props.existing.length > props.capacity);

const showCategory = computed(() => props.categories !== undefined);

const categoryOptions = computed(() => [
  {
    value: CATEGORY_NONE,
    label: t("settings.hotwordImport.dialog.uncategorized"),
  },
  ...(props.categories ?? []).map((name, index) => ({
    value: String(index),
    label: name.trim() === "" ? t("settings.hotwordImport.dialog.unnamed") : name,
  })),
]);

const categoryValue = computed({
  get: () => (categoryIndex.value === null ? CATEGORY_NONE : String(categoryIndex.value)),
  set: (value: string) => {
    categoryIndex.value = value === CATEGORY_NONE ? null : Number(value);
  },
});

const visibleDetails = computed(() => review.value.details.slice(0, 20));
const extraDetailCount = computed(() => Math.max(0, review.value.details.length - 20));

const detailWeightValue = (detail: ImportDetail) => String(detail.weight).trim();

const detailWeightText = (detail: ImportDetail) =>
  `${t("settings.hotwordImport.dialog.weight")} ${detailWeightValue(detail)}`;

const detailReason = (detail: ImportDetail) => {
  switch (detail.reason) {
    case "badFormat":
      return t("settings.hotwordImport.dialog.reason.badFormat");
    case "tooLongChars":
      return t("settings.hotwordImport.dialog.reason.tooLongChars", {
        count: hotwordCharCount(detail.text),
        max: MAX_HOTWORD_CHARS,
      });
    case "tooLongSegments":
      return t("settings.hotwordImport.dialog.reason.tooLongSegments", {
        count: hotwordSegmentCount(detail.text),
        max: MAX_HOTWORD_SEGMENTS,
      });
    case "overCapacity":
      return t("settings.hotwordImport.dialog.reason.overCapacity");
    default:
      return "";
  }
};

const normalizeDefaultCategory = () => {
  const categories = props.categories;
  const index = props.defaultCategoryIndex;
  if (!categories || index == null) return null;
  return index >= 0 && index < categories.length ? index : null;
};

watch(
  () => props.visible,
  (visible) => {
    if (!visible) return;
    showDetails.value = false;
    saveError.value = "";
    categoryIndex.value = normalizeDefaultCategory();
  },
  { immediate: true },
);

watch(text, () => {
  if (saveError.value) saveError.value = "";
});

const handleClose = () => {
  if (saving.value) return;
  emit("close");
};

const handleSave = async () => {
  if (saving.value) return;

  if (listOverLimit.value) {
    saveError.value = t("settings.hotwordImport.dialog.listOverLimit");
    return;
  }

  if (review.value.invalidCount > 0 || review.value.overCapacityCount > 0) {
    showDetails.value = true;
    return;
  }
  if (review.value.importableCount === 0) {
    saveError.value = t("settings.hotwordImport.dialog.noRows");
    return;
  }

  saving.value = true;
  saveError.value = "";
  try {
    await props.onSave(review.value.rows, categoryIndex.value);
    text.value = "";
    showDetails.value = false;
    emit("close");
  } catch (error) {
    saveError.value = error instanceof Error ? error.message : String(error);
  } finally {
    saving.value = false;
  }
};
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
