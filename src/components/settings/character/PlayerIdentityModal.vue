<template>
  <Transition name="modal">
    <div
      v-if="visible"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm"
      @click="handleClose"
    >
      <div
        class="glass-stage flex max-h-[85dvh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-(--rule) bg-(--note) text-(--ink) shadow-2xl"
        @click.stop
      >
        <div class="flex items-center justify-between border-b border-(--rule) px-6 py-5">
          <div class="flex items-center gap-4">
            <div
              class="grid size-11 place-items-center rounded-xl bg-(--stage-accent)/15 text-(--stage-accent)"
            >
              <User :size="22" />
            </div>
            <div>
              <h2 class="m-0 text-lg font-bold">
                {{
                  identityRoleId
                    ? $t("settings.identity.editorTitle")
                    : $t("settings.identity.editorCreateTitle")
                }}
              </h2>
              <p class="m-0 text-sm text-(--muted)">
                {{ $t("settings.identity.editorSubtitle") }}
              </p>
            </div>
          </div>
          <button
            type="button"
            class="stage-icon-btn"
            :aria-label="$t('settings.identity.cancel')"
            @click="handleClose"
          >
            <X :size="20" />
          </button>
        </div>

        <div class="flex-1 space-y-4 overflow-y-auto p-6">
          <div v-if="loading" class="flex h-32 items-center justify-center">
            <div
              class="h-10 w-10 animate-spin rounded-full border-3 border-white/10 border-t-(--stage-accent)"
            ></div>
          </div>

          <template v-else-if="form">
            <div class="flex flex-col gap-1.5">
              <label class="text-xs font-medium text-(--muted)">{{
                $t("settings.identity.fieldName")
              }}</label>
              <input v-model="form.name" class="stage-field" />
            </div>
            <div class="flex flex-col gap-1.5">
              <label class="text-xs font-medium text-(--muted)">{{
                $t("settings.identity.fieldSubtitle")
              }}</label>
              <input v-model="form.subtitle" class="stage-field" />
            </div>
            <div class="flex flex-col gap-1.5">
              <label class="text-xs font-medium text-(--muted)">{{
                $t("settings.identity.fieldPrompt")
              }}</label>
              <textarea v-model="form.prompt" rows="4" class="stage-field"></textarea>
              <p class="text-[11px] leading-relaxed text-(--muted)/80">
                {{ $t("settings.identity.promptPublicHint") }}
              </p>
            </div>

            <!-- 关系：我和各个 AI 角色 / 我的其他身份 -->
            <div id="relation-block-identity" class="flex flex-col gap-2">
              <label class="text-xs font-medium text-(--muted)">{{
                $t("settings.identity.fieldRelations")
              }}</label>
              <p class="text-[11px] leading-relaxed text-(--muted)/80">
                {{ $t("settings.identity.relationsHint") }}
              </p>
              <div v-for="(row, idx) in relationRows" :key="idx" class="flex items-center gap-2">
                <SelectMenu
                  v-model="row.target"
                  class="w-40 shrink-0"
                  :options="relationOptionsFor(row)"
                />
                <ExpandableInput v-model="row.text" class="stage-field flex-1" />
                <button
                  type="button"
                  class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300"
                  :aria-label="$t('settings.identity.delete')"
                  @click="removeRelationRow(idx)"
                >
                  <X :size="16" />
                </button>
              </div>
              <button type="button" class="stage-btn self-start" @click="addRelationRow">
                {{ $t("settings.identity.addRelation") }}
              </button>
            </div>
          </template>
        </div>

        <div class="flex items-center justify-between gap-3 border-t border-(--rule) px-6 py-4">
          <button
            v-if="identityRoleId"
            type="button"
            class="stage-btn border-red-400/30 text-red-300 hover:bg-red-400/15 hover:text-red-200"
            :disabled="saving || deleting"
            @click="removeIdentity"
          >
            {{ $t("settings.identity.delete") }}
          </button>
          <span v-else></span>
          <div class="flex gap-3">
            <button type="button" class="stage-btn" @click="handleClose">
              {{ $t("settings.identity.cancel") }}
            </button>
            <button
              type="button"
              class="stage-btn-primary"
              :disabled="saving || deleting || loading || !form"
              @click="submit"
            >
              {{ $t("settings.identity.save") }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { User, X } from "@lucide/vue";

import SelectMenu from "../../ui/SelectMenu.vue";
import ExpandableInput from "../../ui/ExpandableInput.vue";
import { confirmSaveEffect } from "../../../composables/usePreSaveConfirm";
import {
  useRelationEditor,
  type RelationTargetOption,
} from "../../../composables/useRelationEditor";
import {
  deletePlayerIdentity,
  emptyPlayerIdentity,
  getPlayerIdentity,
  roleKey,
  savePlayerIdentity,
  type PlayerIdentity,
} from "../../../api/services/player-identity";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { useDialogStore } from "../../../stores/modules/ui/dialog";

const props = defineProps<{
  visible: boolean;
  /** 要编辑的身份对应的玩家角色 id；null 表示新建 */
  identityRoleId: number | null;
  /** 关系目标（全部角色 + 其他身份），由设置页统一提供 */
  targets: RelationTargetOption[];
}>();

const emit = defineEmits<{ close: []; saved: [roleId?: number] }>();

const { t } = useI18n();
const uiStore = useUIStore();
const dialogStore = useDialogStore();

const form = ref<PlayerIdentity | null>(null);
const loading = ref(false);
const saving = ref(false);
const deleting = ref(false);

// 不让身份把自己列为「我的身份」关系目标
const relationTargets = computed<RelationTargetOption[]>(() =>
  props.identityRoleId
    ? props.targets.filter((item) => item.value !== roleKey(props.identityRoleId as number))
    : props.targets,
);

const {
  rows: relationRows,
  syncRows,
  addRow,
  removeRow: removeRelationRow,
  fold,
  optionsFor: relationOptionsFor,
} = useRelationEditor(relationTargets);

const addRelationRow = () => {
  addRow(relationTargets.value[0]?.value ?? "");
};

let loadSeq = 0;
watch(
  () => [props.visible, props.identityRoleId] as const,
  async ([visible, identityRoleId]) => {
    const seq = ++loadSeq;
    if (!visible) {
      form.value = null;
      syncRows({});
      loading.value = false;
      return;
    }
    loading.value = true;
    try {
      const identity = identityRoleId
        ? await getPlayerIdentity(identityRoleId)
        : emptyPlayerIdentity();
      if (seq !== loadSeq) return;
      form.value = identity ?? emptyPlayerIdentity();
      syncRows(form.value.relations);
    } catch (e) {
      console.error("读取身份失败:", e);
      uiStore.showError({
        title: t("settings.identity.msg.saveFailTitle"),
        message: typeof e === "string" ? e : (e as Error).message,
      });
      emit("close");
    } finally {
      if (seq === loadSeq) loading.value = false;
    }
  },
  { immediate: true },
);

const handleClose = () => {
  if (saving.value || deleting.value) return;
  emit("close");
};

const submit = async () => {
  const current = form.value;
  if (!current) return;
  if (!current.name.trim()) {
    uiStore.showError({
      title: t("settings.identity.msg.saveFailTitle"),
      message: t("settings.identity.msg.nameRequired"),
    });
    return;
  }

  const confirmed = await confirmSaveEffect(
    (save) => t("settings.identity.saveConfirm", { save }),
    t("settings.identity.saveConfirmNoSave"),
  );
  if (!confirmed) return;

  saving.value = true;
  try {
    const saved = await savePlayerIdentity({ ...current, relations: fold() });
    emit("saved", saved.role_id ?? undefined);
    uiStore.showSuccess({
      title: t("settings.identity.msg.savedTitle"),
      message: t("settings.identity.msg.savedMsg"),
    });
  } catch (e: any) {
    uiStore.showError({
      title: t("settings.identity.msg.saveFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.identity.msg.saveFailTitle"),
    });
  } finally {
    saving.value = false;
  }
};

const removeIdentity = async () => {
  const current = form.value;
  if (!current || !current.role_id) return;
  const confirmed = await dialogStore.confirm(
    t("settings.identity.msg.deleteConfirm", { name: current.name }),
  );
  if (!confirmed) return;
  deleting.value = true;
  try {
    await deletePlayerIdentity(current.role_id);
    emit("saved");
  } catch (e: any) {
    uiStore.showError({
      title: t("settings.identity.msg.deleteFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.identity.msg.deleteFailTitle"),
    });
  } finally {
    deleting.value = false;
  }
};
</script>

<style scoped>
.modal-enter-active,
.modal-leave-active {
  transition: opacity 0.2s ease;
}
.modal-enter-from,
.modal-leave-to {
  opacity: 0;
}
</style>
