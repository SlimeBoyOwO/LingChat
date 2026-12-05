<template>
  <Teleport to="body">
    <Transition name="modal">
      <div
        v-if="visible"
        class="fixed inset-0 z-[10000] flex items-center justify-center bg-black/45 p-4 backdrop-blur-sm"
        @click="handleClose"
      >
        <div
          class="glass-stage flex h-[85dvh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-(--rule) bg-(--note) text-(--ink) shadow-2xl"
          @click.stop
        >
          <div
            class="flex shrink-0 items-center justify-between gap-3 border-b border-(--rule) px-5 py-4 sm:px-6"
          >
            <div class="flex min-w-0 items-center gap-3">
              <div
                class="grid size-10 shrink-0 place-items-center rounded-xl bg-(--slip) text-(--stage-accent)"
              >
                <Globe :size="20" />
              </div>
              <div class="min-w-0">
                <h2 class="text-lg font-semibold">
                  {{ $t("settings.asr.globalHotword.dialog.title") }}
                </h2>
                <p class="mt-0.5 text-xs text-(--muted) sm:text-sm">
                  {{ $t("settings.asr.globalHotword.dialog.subtitle") }}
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
            <div v-else class="mx-auto max-w-3xl">
              <!-- `role-id=0` 仅作新建条目的占位，不入库、不上行 -->
              <HotwordSettings
                v-model="draft"
                :role-id="0"
                :model-capability="modelCapability"
                scope="global"
                :save-hotwords="saveHotwordRows"
              />
            </div>
          </div>

          <div
            class="flex shrink-0 flex-wrap items-center justify-between gap-3 border-t border-(--rule) px-5 py-3.5 sm:px-6"
          >
            <span class="text-sm text-(--muted)">
              {{ $t("settings.asr.globalHotword.dialog.footerHint") }}
            </span>
            <div class="flex gap-2.5">
              <button type="button" class="stage-btn" @click="handleClose">
                {{ $t("settings.asr.globalHotword.dialog.footer.cancel") }}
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
                    ? $t("settings.asr.globalHotword.dialog.footer.saving")
                    : $t("settings.asr.globalHotword.dialog.footer.save")
                }}
              </button>
            </div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Globe, X } from "@lucide/vue";

import {
  getGlobalHotwords,
  saveGlobalHotwords,
  type RoleHotword,
  type RoleHotwordDraft,
} from "@/api/services/hotword";
import HotwordSettings from "@/components/settings/character/HotwordSettings.vue";
import { refreshSceneHotwords } from "@/composables/asr/hotwords";
import { useAsrModelCapability } from "@/composables/asr/modelCapability";
import { useDialogStore } from "@/stores/modules/ui/dialog";

const props = defineProps<{ visible: boolean }>();
const emit = defineEmits<{ close: [] }>();

const { t } = useI18n();
const dialogStore = useDialogStore();
const modelCapability = useAsrModelCapability();

const loading = ref(false);
const saving = ref(false);
/** 草稿：编辑只进这里，提交由底部「保存」负责，「取消」即丢弃（与角色热词同款）。 */
const draft = ref<RoleHotwordDraft>({ hotwords: [] });

watch(
  () => props.visible,
  async (visible) => {
    if (!visible) return;
    loading.value = true;
    try {
      // 保存是整表替换，读失败必须禁止进入，否则空草稿保存会清空全局热词
      const hotwords = await getGlobalHotwords();
      draft.value = { hotwords };
    } catch (e) {
      console.error("[GlobalHotwordDialog] 读取全局热词失败:", e);
      await dialogStore.alert(t("settings.asr.globalHotword.dialog.loadFailed"));
      emit("close");
    } finally {
      loading.value = false;
    }
  },
);

const handleClose = () => emit("close");

/** 批量导入保存：只上行 {text, weight}；成功后刷新运行时缓存。 */
const saveHotwordRows = async (rows: RoleHotword[]) => {
  await saveGlobalHotwords(rows.map(({ text, weight }) => ({ text, weight })));
  void refreshSceneHotwords();
};

const save = async () => {
  saving.value = true;
  try {
    await saveGlobalHotwords(draft.value.hotwords.map(({ text, weight }) => ({ text, weight })));
    // 运行时缓存与库同步（识别时注入的就是这份）：保存成功后重取
    void refreshSceneHotwords();
    emit("close");
  } catch (e) {
    console.error("[GlobalHotwordDialog] 保存全局热词失败:", e);
    await dialogStore.alert(t("settings.asr.globalHotword.dialog.saveFailed"));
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
