<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit pane="main" class="max-w-[1240px]" :title="$t('nav.save')">
      <template #lead>
        <SaveIcon :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
      </template>

      <div class="space-y-7">
        <GlassSection :title="$t('settings.save.create.title')" bare>
          <div class="stage-card space-y-3 p-4">
            <!-- 本局身份：只读展示 -->
            <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-(--muted)">
              <UserRound :size="13" class="shrink-0" />
              <span>{{ $t("settings.save.create.identityLabel") }}</span>
              <span class="font-semibold text-(--ink)">
                {{ gameStore.userName || $t("settings.save.create.identityUnknown") }}
              </span>
            </div>
            <form class="flex flex-wrap gap-2" @submit.prevent="handleCreateSave">
              <input
                v-model="newSaveTitle"
                type="text"
                class="stage-field min-w-0 flex-1 basis-56 py-2"
                :placeholder="$t('settings.save.create.placeholder')"
                :aria-label="$t('settings.save.create.placeholder')"
              />
              <button type="submit" class="stage-btn-primary" :disabled="actionLoading !== null">
                <LoaderCircle v-if="actionLoading === -1" :size="15" class="animate-spin" />
                <Plus v-else :size="15" />
                {{
                  actionLoading === -1
                    ? $t("settings.save.create.creating")
                    : $t("settings.save.create.button")
                }}
              </button>
            </form>
          </div>
        </GlassSection>

        <GlassSection :title="$t('settings.save.list.title')" bare>
          <p
            v-if="error"
            class="rounded-xl border border-dashed border-red-400/30 px-6 py-10 text-center text-sm text-red-300"
          >
            {{ $t("settings.save.list.loadFailed", { error }) }}
          </p>
          <p
            v-else-if="!saves.length"
            class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
          >
            {{ loading ? $t("settings.shared.loading") : $t("settings.save.list.empty") }}
          </p>

          <div v-else class="space-y-5">
            <div
              class="grid grid-cols-1 gap-4 transition-opacity sm:grid-cols-2 xl:grid-cols-3"
              :class="{ 'opacity-60': loading }"
            >
              <article
                v-for="(save, index) in saves"
                :key="save.id"
                class="group stage-card flex flex-col overflow-hidden transition-[border-color,box-shadow,transform] duration-200 hover:-translate-y-0.5 hover:border-white/30"
                :class="{
                  'border-(--stage-accent)! shadow-[0_0_0_1px_var(--stage-accent),0_0_14px_color-mix(in_srgb,var(--stage-accent)_35%,transparent)]':
                    isCurrentSave(save.id),
                }"
              >
                <!-- 截图预览 -->
                <div
                  class="relative aspect-video overflow-hidden border-b border-(--rule) bg-black/40"
                >
                  <img
                    v-if="save.screenshot"
                    :src="`${convertFileSrc(save.screenshot)}?v=${save.update_date}`"
                    class="size-full animate-[fadeIn_0.4s_ease] object-cover"
                    alt="game screenshot"
                  />
                  <div
                    v-else
                    class="flex size-full flex-col items-center justify-center gap-1 text-(--muted)/70"
                  >
                    <SaveIcon :size="24" />
                    <span class="text-xs">{{ $t("settings.save.list.noScreenshot") }}</span>
                  </div>
                  <span
                    v-if="isCurrentSave(save.id)"
                    class="absolute top-2 left-2 rounded-full bg-(--stage-accent) px-2 py-0.5 text-[11px] font-semibold text-(--stage-on-accent) shadow-md"
                  >
                    {{ $t("settings.save.list.current") }}
                  </span>
                </div>

                <!-- 存档信息 -->
                <div class="flex flex-1 flex-col gap-2 p-3.5">
                  <div
                    class="flex items-center justify-between gap-2 text-xs text-(--muted) tabular-nums"
                  >
                    <span class="font-semibold">No.{{ pageOffset + index + 1 }}</span>
                    <span class="flex items-center gap-1">
                      <Clock :size="11" />
                      {{ formatDate(save.update_date) }}
                    </span>
                  </div>

                  <!-- 标题：双击修改 -->
                  <div class="flex min-h-7 items-center">
                    <input
                      v-if="editingSaveId === save.id"
                      v-model="editTitleText"
                      v-focus
                      class="stage-field px-2 py-1 font-semibold"
                      @blur="handleSaveTitle(save.id)"
                      @keyup.enter="handleSaveTitle(save.id)"
                    />
                    <div
                      v-else
                      class="max-w-full cursor-pointer truncate font-semibold transition-colors select-none hover:text-(--stage-accent)"
                      :title="$t('settings.save.list.editTitleTip')"
                      @dblclick="startEditTitle(save)"
                    >
                      {{ save.title || $t("settings.save.list.untitled") }}
                    </div>
                  </div>

                  <p
                    class="line-clamp-2 min-h-[2.8em] text-xs leading-[1.4] text-(--muted) italic"
                    :title="save.last_message"
                  >
                    {{ save.last_message || $t("settings.save.list.noMessage") }}
                  </p>

                  <p v-if="save.identity_name" class="truncate text-xs text-(--earned)/80">
                    {{ $t("settings.save.list.identityLabel", { name: save.identity_name }) }}
                  </p>

                  <!-- 操作 -->
                  <div class="mt-auto flex gap-2 border-t border-(--rule) pt-3">
                    <button
                      type="button"
                      class="stage-btn flex-1 px-2 text-xs"
                      :disabled="actionLoading !== null"
                      @click="handleLoadSave(save.id)"
                    >
                      <FolderOpen :size="14" />
                      {{
                        actionLoading === save.id
                          ? $t("settings.save.action.reading")
                          : $t("settings.save.action.load")
                      }}
                    </button>
                    <button
                      type="button"
                      class="flex-1 px-2 text-xs"
                      :class="isCurrentSave(save.id) ? 'stage-btn-primary' : 'stage-btn'"
                      :disabled="actionLoading !== null"
                      @click="handleSaveGame(save.id)"
                    >
                      <SaveIcon :size="14" />
                      {{
                        actionLoading === save.id
                          ? $t("settings.save.action.saving")
                          : $t(
                              isCurrentSave(save.id)
                                ? "settings.save.action.update"
                                : "settings.save.action.overwrite",
                            )
                      }}
                    </button>
                    <button
                      type="button"
                      class="stage-icon-btn rounded-lg hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-40"
                      :title="$t('settings.save.action.delete')"
                      :aria-label="$t('settings.save.action.delete')"
                      :disabled="actionLoading !== null"
                      @click="handleDeleteSave(save.id)"
                    >
                      <LoaderCircle
                        v-if="actionLoading === save.id"
                        :size="15"
                        class="animate-spin"
                      />
                      <Trash2 v-else :size="15" />
                    </button>
                  </div>
                </div>
              </article>
            </div>

            <GlassPagination v-model="page" :total-pages="totalPages" />
          </div>
        </GlassSection>
      </div>
    </GlassSplit>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, onMounted, onBeforeUnmount, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import GlassPagination from "@/components/ui/GlassPagination.vue";
import { useGameStore } from "../../../stores/modules/game";
import { applyWebInitData } from "../../../stores/modules/game/actions";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { useDialogStore } from "../../../stores/modules/ui/dialog";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { eventQueue } from "../../../core/events/event-queue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { SaveInfo } from "../../../types";
import type { WebInitData } from "../../../api/services/game-info";
import { unlockAchievement } from "@/api/services/achievement";
import {
  Clock,
  FolderOpen,
  LoaderCircle,
  Plus,
  Save as SaveIcon,
  Trash2,
  UserRound,
} from "@lucide/vue";

interface SaveListResponse {
  saves: SaveInfo[];
  total: number;
}

interface CreateSaveResponse {
  save_id: number;
  message: string;
}

const gameStore = useGameStore();
const uiStore = useUIStore();
const dialogStore = useDialogStore();
const router = useRouter();
const { t } = useI18n();

const PAGE_SIZE = 6;
const saves = ref<SaveInfo[]>([]);
const page = ref(1);
const total = ref(0);
const totalPages = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)));
const pageOffset = computed(() => (page.value - 1) * PAGE_SIZE);
/** 请求序号：快速翻页时丢弃过期结果 */
let fetchSeq = 0;
const newSaveTitle = ref("");
const loading = ref(false);
const error = ref<string | null>(null);
/** 自动存档事件监听句柄，卸载时解绑 */
let unlistenAutoSave: UnlistenFn | null = null;
const actionLoading = ref<number | null>(null);

// Title editing state
const editingSaveId = ref<number | null>(null);
const editTitleText = ref("");

// Custom directive for input auto-focus
const vFocus = {
  mounted: (el: HTMLInputElement) => el.focus(),
};

const startEditTitle = (save: SaveInfo) => {
  editingSaveId.value = save.id;
  editTitleText.value = save.title;
};

const handleSaveTitle = async (saveId: number) => {
  const newTitle = editTitleText.value.trim();
  if (!newTitle) {
    uiStore.showWarning({
      title: t("settings.save.msg.warnTitle"),
      message: t("settings.save.msg.nameRequired"),
    });
    editingSaveId.value = null;
    return;
  }

  const save = saves.value.find((s) => s.id === saveId);
  if (save && save.title === newTitle) {
    editingSaveId.value = null;
    return;
  }

  try {
    await invoke("update_save_title", { saveId, title: newTitle });
    if (save) {
      save.title = newTitle;
    }
    uiStore.showSuccess({
      title: t("settings.save.msg.renameSuccessTitle"),
      message: t("settings.save.msg.renameSuccessMsg"),
    });
  } catch (e: any) {
    console.error("修改存档名称失败:", e);
    uiStore.showError({
      title: t("settings.save.msg.renameFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.save.msg.unknownError"),
    });
  } finally {
    editingSaveId.value = null;
  }
};

/** 该存档是不是本局正在进行的那一个（决定「更新存档」按钮与卡片高亮） */
const isCurrentSave = (saveId: number) => gameStore.currentSaveId === saveId;

const formatDate = (dateString: string): string => {
  const date = new Date(dateString);
  const pad = (n: number) => n.toString().padStart(2, "0");
  return `${date.getFullYear()}.${pad(date.getMonth() + 1)}.${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
};

const fetchSaves = async () => {
  const seq = ++fetchSeq;
  loading.value = true;
  error.value = null;
  try {
    const result = await invoke<SaveListResponse>("list_saves", {
      page: page.value,
      pageSize: PAGE_SIZE,
    });
    if (seq !== fetchSeq) return;
    total.value = result.total;
    // 删除后当前页可能越界，退回末页重新拉取
    if (!result.saves.length && page.value > totalPages.value) {
      page.value = totalPages.value;
      return;
    }
    saves.value = result.saves;
    unlockAchievement("save_feature").catch(console.error);
  } catch (e: any) {
    if (seq !== fetchSeq) return;
    console.error("获取存档列表失败:", e);
    error.value = typeof e === "string" ? e : e.message || t("settings.save.msg.unknownError");
  } finally {
    if (seq === fetchSeq) loading.value = false;
  }
};

watch(page, () => void fetchSaves());

/** 新建或写入的存档按更新时间排在最前，回到第一页显示它 */
const showLatest = async () => {
  if (page.value === 1) await fetchSaves();
  else page.value = 1;
};

const handleCreateSave = async () => {
  if (!newSaveTitle.value.trim()) {
    uiStore.showWarning({
      title: t("settings.save.msg.warnTitle"),
      message: t("settings.save.msg.nameEmpty"),
    });
    return;
  }
  actionLoading.value = -1;
  try {
    const created = await invoke<CreateSaveResponse>("create_save", {
      title: newSaveTitle.value.trim(),
      ...(await gameStore.collectSaveProgress()),
    });
    // 建档后本局就绑定到这个存档了 → 身份锁定，UI 立刻反映
    if (typeof created?.save_id === "number") {
      gameStore.activeSaveId = created.save_id;
    }
    // 新建的档即本局当前存档，之后快速存档就落在它身上
    gameStore.currentSaveId = created.save_id;
    newSaveTitle.value = "";
    uiStore.showSuccess({
      title: t("settings.save.msg.createSuccessTitle"),
      message: t("settings.save.msg.createSuccessMsg"),
    });
    await showLatest();
  } catch (e: any) {
    console.error("创建存档失败:", e);
    uiStore.showError({
      title: t("settings.save.msg.createFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.save.msg.unknownError"),
    });
  } finally {
    actionLoading.value = null;
  }
};

const handleLoadSave = async (saveId: number) => {
  const confirmed = await dialogStore.confirm(t("settings.save.msg.loadConfirm"));
  if (!confirmed) return;
  actionLoading.value = saveId;
  eventQueue.clear();
  try {
    const gameInfo = await invoke<WebInitData>("load_save", { saveId });
    applyWebInitData(gameStore.$state, gameInfo);
    // 读进来的档成为本局当前存档
    gameStore.currentSaveId = saveId;

    gameStore.scriptReadCursor = null;
    // 存档带剧本进度时后端已从存档点续跑引擎，前端同步回到剧情模式；否则回到自由对话
    if (gameInfo.active_script) {
      gameStore.enterStoryMode(gameInfo.active_script);
    } else {
      gameStore.exitStoryMode();
    }
    eventQueue.clear();
    eventQueue.resume();
    uiStore.showSuccess({
      title: t("settings.save.msg.loadSuccessTitle"),
      message: t("settings.save.msg.loadSuccessMsg"),
    });
    // 主菜单读取存档后自动进入聊天页；游戏内/投屏窗口内保持在原界面
    if (router.currentRoute.value.path === "/") {
      uiStore.showSettings = false;
      router.push("/chat");
    }
  } catch (e: any) {
    console.error("读取存档失败:", e);
    uiStore.showError({
      title: t("settings.save.msg.loadFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.save.msg.unknownError"),
    });
  } finally {
    eventQueue.resume();
    actionLoading.value = null;
  }
};

const handleSaveGame = async (saveId: number) => {
  // 往本局自己的档里写只是把进度落回原处，不丢任何东西，不必再问一次覆盖确认
  const isCurrent = isCurrentSave(saveId);
  if (!isCurrent && !(await dialogStore.confirm(t("settings.save.msg.overwriteConfirm")))) return;
  actionLoading.value = saveId;
  try {
    await invoke("update_save", { saveId, ...(await gameStore.collectSaveProgress()) });
    uiStore.showSuccess({
      title: t(
        isCurrent
          ? "settings.save.msg.updateSuccessTitle"
          : "settings.save.msg.overwriteSuccessTitle",
      ),
      message: t(
        isCurrent ? "settings.save.msg.updateSuccessMsg" : "settings.save.msg.overwriteSuccessMsg",
      ),
    });
    await showLatest();
  } catch (e: any) {
    console.error("保存游戏失败:", e);
    uiStore.showError({
      title: t("settings.save.msg.overwriteFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.save.msg.unknownError"),
    });
  } finally {
    actionLoading.value = null;
  }
};

const handleDeleteSave = async (saveId: number) => {
  if (!(await dialogStore.confirm(t("settings.save.msg.deleteConfirm")))) return;
  actionLoading.value = saveId;
  try {
    await invoke("delete_save", { saveId });
    // 删掉的正好是本局绑定的存档 → 本局解除绑定，身份重新可切换
    if (gameStore.activeSaveId === saveId) {
      gameStore.activeSaveId = null;
    }
    // 删掉的是本局当前存档：解绑，下次快速存档重新引导建档
    if (isCurrentSave(saveId)) gameStore.currentSaveId = null;
    uiStore.showSuccess({
      title: t("settings.save.msg.deleteSuccessTitle"),
      message: t("settings.save.msg.deleteSuccessMsg"),
    });
    await fetchSaves();
  } catch (e: any) {
    console.error("删除存档失败:", e);
    uiStore.showError({
      title: t("settings.save.msg.deleteFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.save.msg.unknownError"),
    });
  } finally {
    actionLoading.value = null;
  }
};

onMounted(async () => {
  fetchSaves();
  // 自动存档不在本页触发，但它会换掉列表里那条自动存档的时间戳与截图：
  // 不在这里补听一次，就得等重开程序才看得到更新。
  unlistenAutoSave = await listen("save:auto-saved", () => void fetchSaves());
});

onBeforeUnmount(() => {
  unlistenAutoSave?.();
  unlistenAutoSave = null;
});
</script>

<style scoped>
@keyframes fadeIn {
  from {
    opacity: 0;
  }
  to {
    opacity: 1;
  }
}
</style>
