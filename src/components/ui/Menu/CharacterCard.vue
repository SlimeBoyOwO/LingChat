<template>
  <article
    class="group stage-card relative flex gap-4 p-4 transition-[border-color,box-shadow] duration-200 hover:border-white/30"
    :class="{
      'border-(--stage-accent)! shadow-[0_0_0_1px_var(--stage-accent),0_0_14px_color-mix(in_srgb,var(--stage-accent)_35%,transparent)]':
        isSelected(),
    }"
  >
    <div
      class="text-brand absolute -top-2 -left-2 z-10 flex h-6 w-6 -rotate-18 transform items-center justify-center rounded-full shadow-md"
    >
      <Cat :size="20" />
    </div>

    <!-- 头像：双圈头像框，纵向落在约三分之一高度处 -->
    <div class="flex shrink-0 flex-col items-center">
      <span class="flex-1" />
      <div class="relative rounded-full p-1.5">
        <span class="absolute inset-0 rounded-full border border-white/25" aria-hidden="true" />
        <span
          class="absolute right-[14.6%] bottom-[14.6%] size-2.5 translate-x-1/2 translate-y-1/2 rounded-full border-[1.5px] border-(--stage-accent) bg-[#1d2029]"
          aria-hidden="true"
        />
        <div
          class="size-20 overflow-hidden rounded-full border-2 border-(--stage-accent)/70 shadow-lg md:size-24"
        >
          <img
            v-if="avatar && !avatarFailed"
            :src="avatar"
            :alt="name"
            class="size-full object-cover transition-transform duration-500 group-hover:scale-110"
            @error="avatarFailed = true"
          />
          <span
            v-else-if="resourceMissing"
            class="grid size-full place-items-center bg-amber-400/15 text-amber-300"
            aria-hidden="true"
          >
            <TriangleAlert :size="30" />
          </span>
          <span
            v-else
            class="grid size-full place-items-center bg-(--stage-accent)/15 text-3xl text-white/80"
            aria-hidden="true"
            >{{ Array.from(name || title || "")[0] || "?" }}</span
          >
        </div>
      </div>
      <span class="bg-brand mt-2 h-1 w-6 rounded-full" aria-hidden="true" />
      <span class="flex-[2]" />
    </div>

    <div class="flex min-w-0 flex-1 flex-col">
      <div class="flex items-start gap-2">
        <div class="min-w-0 flex-1">
          <h3 class="flex items-baseline gap-2">
            <span class="truncate text-lg font-bold tracking-wide">{{ name }}</span>
            <span v-if="subName" class="truncate text-sm text-(--muted)">{{ subName }}</span>
          </h3>
          <p v-if="title && title !== name" class="mt-0.5 truncate text-sm text-(--muted)">
            {{ title }}
          </p>
        </div>

        <div class="-me-1.5 -mt-1 flex shrink-0 items-center">
          <button
            type="button"
            class="stage-icon-btn size-7"
            :title="favored ? $t('ui.characterCard.unfav') : $t('ui.characterCard.fav')"
            :aria-label="favored ? $t('ui.characterCard.unfav') : $t('ui.characterCard.fav')"
            :aria-pressed="favored"
            @click.stop="handleToggleFavored"
          >
            <Star :size="15" :class="{ 'fill-amber-400 text-amber-400': favored }" />
          </button>
          <!-- 换装：服装多于一套时才提供；资源丢失时没有可读配置 -->
          <button
            v-if="!resourceMissing && clothes.length > 1"
            type="button"
            class="stage-icon-btn size-7"
            :title="$t('ui.characterCard.outfit')"
            :aria-label="$t('ui.characterCard.outfit')"
            @click.stop="outfitOpen = true"
          >
            <svg
              xmlns="http://www.w3.org/2000/svg"
              width="16"
              height="16"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d="M10 5a2 2 0 1 1 2 2v1.5" />
              <path d="m12 8.5-8.6 7a1.5 1.5 0 0 0 .95 2.66h15.3a1.5 1.5 0 0 0 .95-2.66z" />
            </svg>
          </button>
          <template v-if="!resourceMissing">
            <RoleExportMenu :role-id="id" :role-name="name" />
            <button
              type="button"
              class="stage-icon-btn size-7"
              :title="$t('ui.characterCard.settings')"
              :aria-label="$t('ui.characterCard.settings')"
              @click.stop="openSettingsModal"
            >
              <Settings :size="15" />
            </button>
          </template>
        </div>
      </div>

      <div
        v-if="
          resourceMissing ||
          (source && source !== 'game') ||
          !relationReady ||
          (isInScene() && !isSelected())
        "
        class="mt-1.5 flex flex-wrap items-center gap-1.5"
      >
        <PluginTag :source="source" />
        <!-- 资源丢失角标 -->
        <span
          v-if="resourceMissing"
          class="flex items-center gap-1 rounded-full border border-amber-300/40 bg-amber-500/15 px-2 py-px text-[11px] text-amber-200"
        >
          <TriangleAlert :size="11" />
          {{ $t("ui.characterCard.resourceLost") }}
        </span>
        <!-- 关系未就绪角标 -->
        <span
          v-if="!relationReady"
          class="rounded-full border border-amber-300/40 bg-amber-500/15 px-2 py-px text-[11px] text-amber-200"
        >
          {{ $t("game.relationGuard.badge") }}
        </span>
        <span
          v-if="!resourceMissing && isInScene() && !isSelected()"
          class="flex items-center gap-1 rounded-full border border-(--rule) px-2 py-px text-[11px] text-(--muted)"
        >
          <span class="size-1.5 rounded-full bg-emerald-400" />
          {{ $t("ui.characterCard.inScene") }}
        </span>
      </div>

      <p v-if="resourceMissing" class="mt-2 text-[13px] leading-relaxed text-amber-200/90">
        {{ $t("ui.characterCard.resourceLostHint", { folder: resourceFolder || "?" }) }}
      </p>
      <p
        v-else
        class="mt-2 line-clamp-3 text-[15px] leading-relaxed text-(--ink)/80"
        :title="info || undefined"
      >
        {{ info || $t("ui.characterCard.noInfo") }}
      </p>

      <div class="mt-auto flex items-center justify-end gap-2 pt-3">
        <template v-if="resourceMissing">
          <button type="button" class="stage-btn px-2.5 py-1 text-xs" @click="openResourceFolder">
            <FolderOpen :size="13" />
            {{ $t("ui.characterCard.openFolder") }}
          </button>
          <button
            type="button"
            class="stage-btn px-2.5 py-1 text-xs disabled:pointer-events-none disabled:opacity-50"
            :disabled="restoring"
            @click="restoreResource"
          >
            <PackageOpen :size="13" :class="{ 'animate-pulse': restoring }" />
            {{ $t("ui.characterCard.importResource") }}
          </button>
          <button
            type="button"
            class="stage-btn px-2.5 py-1 text-xs hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-50"
            :disabled="deleting"
            @click="deleteRole"
          >
            <Trash2 :size="13" />
            {{ $t("ui.characterCard.delete") }}
          </button>
        </template>
        <span
          v-else-if="isSelected()"
          class="flex items-center gap-1.5 text-xs font-semibold text-(--stage-accent)"
        >
          <Check :size="14" />
          {{ $t("ui.characterCard.selected") }}
        </span>
        <template v-else>
          <!-- 多人对话：加入 / 退场 -->
          <button
            v-if="!isInScene()"
            type="button"
            class="stage-btn px-3 py-1 text-xs"
            @click="joinScene"
          >
            {{ $t("ui.characterCard.join") }}
          </button>
          <button
            v-else
            type="button"
            class="stage-btn px-3 py-1 text-xs hover:bg-red-400/15 hover:text-red-300"
            @click="leaveScene"
          >
            {{ $t("ui.characterCard.leave") }}
          </button>
          <button
            type="button"
            class="stage-btn-primary px-3.5 py-1 text-xs"
            @click="selectCharacter"
          >
            {{ $t("ui.characterCard.select") }}
          </button>
        </template>
      </div>
    </div>
  </article>

  <!-- 换装：横排展示各套立绘，点选即换上 -->
  <Transition name="modal">
    <div
      v-if="outfitOpen"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4 backdrop-blur-md"
      @click="outfitOpen = false"
    >
      <div
        class="relative flex max-h-[85dvh] w-full max-w-4xl flex-col overflow-hidden rounded-3xl border border-white/20 bg-slate-900/40 shadow-2xl backdrop-blur-2xl"
        role="dialog"
        aria-modal="true"
        :aria-label="name"
        @click.stop
      >
        <div class="flex items-center gap-4 border-b border-white/10 bg-white/10 p-6">
          <img
            v-if="avatar && !avatarFailed"
            :src="avatar"
            class="h-16 w-16 rounded-2xl border-2 border-indigo-500/50 object-cover"
          />
          <div class="flex-1">
            <h2 class="text-2xl leading-none font-bold text-white">{{ name }}</h2>
            <p class="mt-1 text-sm tracking-tighter text-indigo-300">
              {{ $t("ui.characterCard.outfit") }}
            </p>
          </div>
          <button
            type="button"
            :aria-label="$t('common.close')"
            class="rounded-full p-2 text-white/50 transition-colors hover:bg-red-500/20 hover:text-white"
            @click="outfitOpen = false"
          >
            <X class="h-6 w-6" />
          </button>
        </div>

        <div class="flex-1 overflow-y-auto p-6">
          <section>
            <h3 class="mb-4 flex items-center gap-2 font-bold text-white">
              <span class="h-4 w-1 rounded-full bg-indigo-500"></span>
              {{ $t("ui.characterCard.outfits") }}
            </h3>
            <div class="clothes-scroll flex snap-x gap-4 overflow-x-auto pb-2">
              <button
                v-for="cloth in clothes"
                :key="cloth.title"
                type="button"
                class="group w-48 shrink-0 cursor-pointer snap-start"
                :aria-pressed="isClothesSelected(cloth.title)"
                @click="selectClothes(cloth.title)"
              >
                <div
                  :class="[
                    'relative mb-2 aspect-1/2 overflow-hidden rounded-xl border-2 transition-all',
                    isClothesSelected(cloth.title)
                      ? 'border-indigo-400 shadow-[0_0_15px_rgba(129,140,248,0.5)]'
                      : 'border-white/10',
                  ]"
                >
                  <img
                    :src="cloth.avatar"
                    :alt="cloth.title"
                    class="h-full w-full object-cover transition-transform duration-300 group-hover:scale-105"
                  />
                  <div
                    v-if="isClothesSelected(cloth.title)"
                    class="absolute top-1 right-1 rounded-full bg-indigo-500 p-1"
                  >
                    <Check class="h-4 w-4 text-white" />
                  </div>
                </div>
                <p class="truncate text-center text-xs text-white/80">{{ cloth.title }}</p>
              </button>
            </div>
          </section>
        </div>
      </div>
    </div>
  </Transition>

  <SettingsCharacterInfo
    :visible="isSettingsModalVisible"
    :role-id="id"
    :title="name"
    :source="source"
    :clothes="clothes"
    @close="closeSettingsModal"
    @saved="handleSettingsSaved"
  />
</template>

<script setup lang="ts">
import { onActivated, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import SettingsCharacterInfo from "@/components/settings/pages/SettingsCharacterInfo.vue";
import RoleExportMenu from "@/components/ui/RoleExportMenu.vue";
import PluginTag from "@/components/ui/PluginTag.vue";
import {
  selectCharacter as selectCharacterApi,
  selectClothes as selectClothesApi,
  deleteCharacter as deleteCharacterApi,
} from "@/api/services/character";
import { useRoleImportExport } from "@/composables/useRoleImportExport";
import { useGameStore } from "@/stores/modules/game";
import { applyWebInitData } from "@/stores/modules/game/actions";
import { eventQueue } from "@/core/events/event-queue";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useUIStore } from "@/stores/modules/ui/ui";
import {
  Cat,
  Check,
  FolderOpen,
  PackageOpen,
  Settings,
  Star,
  Trash2,
  TriangleAlert,
  X,
} from "@lucide/vue";
import type { Clothes } from "@/types";

interface CharacterProps {
  id: number;
  avatar?: string;
  name?: string;
  title?: string;
  subName?: string;
  info?: string;
  clothes?: Clothes[];
  resourceFolder?: string;
  /** 角色目录或设定文件已不存在 */
  resourceMissing?: boolean;
  /** 来源："game" 或提供该角色的插件 id。 */
  source?: string | null;
  favored?: boolean;
}

const props = withDefaults(defineProps<CharacterProps>(), {
  avatar: "",
  name: "Unknown",
  info: "",
  clothes: () => [],
  resourceFolder: "",
  resourceMissing: false,
  favored: false,
});

const emit = defineEmits(["saved", "favoredChange"]);

const avatarFailed = ref(false);
watch(
  () => props.avatar,
  () => {
    avatarFailed.value = false;
  },
);
const isSettingsModalVisible = ref(false);
function handleToggleFavored(): void {
  emit("favoredChange", props.id);
}

const { t } = useI18n();
const gameStore = useGameStore();
const dialogStore = useDialogStore();
const uiStore = useUIStore();

// 资源丢失态：补回资源走现有导入流程，目录名一致时后端会匹配回本条角色记录。
const { pickAndImport } = useRoleImportExport();
const restoring = ref(false);
const restoreResource = async () => {
  restoring.value = true;
  try {
    await pickAndImport("rename");
    emit("saved");
  } finally {
    restoring.value = false;
  }
};

const openResourceFolder = () => void invoke("open_characters_folder");

const deleting = ref(false);
const deleteRole = async () => {
  const title = props.title || props.name;
  const confirmed = await dialogStore.confirm(
    t("settings.characterInfo.delete.confirmMessage", { title }),
    t("settings.characterInfo.delete.confirmTitle"),
  );
  if (!confirmed) return;
  deleting.value = true;
  try {
    await deleteCharacterApi(props.id, false);
    uiStore.showSuccess({
      title: t("settings.characterInfo.delete.successTitle"),
      message: t("settings.characterInfo.delete.successMessage", { title }),
    });
    emit("saved");
  } catch (error: any) {
    uiStore.showError({
      title: t("settings.characterInfo.delete.failTitle"),
      message: typeof error === "string" ? error : error?.message || "未知错误",
    });
  } finally {
    deleting.value = false;
  }
};

const isSelected = () => gameStore.mainRoleId === props.id;
const isClothesSelected = (clothes_name: string) =>
  gameStore.getGameRole(props.id)?.clothesName === clothes_name;

/** 换装弹窗：Esc 关闭 */
const outfitOpen = ref(false);
const onOutfitKeydown = (e: KeyboardEvent) => {
  if (e.key === "Escape") outfitOpen.value = false;
};
watch(outfitOpen, (open) => {
  if (open) window.addEventListener("keydown", onOutfitKeydown);
  else window.removeEventListener("keydown", onOutfitKeydown);
});
onUnmounted(() => window.removeEventListener("keydown", onOutfitKeydown));

const selectCharacter = async () => {
  const confirmed = await dialogStore.confirm(t("ui.characterCard.confirmSwitch"));
  if (!confirmed) return;

  try {
    const data = await selectCharacterApi(props.id);
    applyWebInitData(gameStore.$state, data);
    eventQueue.clear();
    eventQueue.resume();
  } catch (error) {
    console.error("切换角色失败:", error);
  }
};

const selectClothes = async (clothes_name: string) => {
  try {
    const response = await selectClothesApi(props.id, clothes_name);

    if (response.success) {
      const role = gameStore.getGameRole(props.id);
      if (role) {
        role.clothesName = clothes_name;
      }
    }
  } catch (error) {
    console.error("选择衣服失败:", error);
  }
};

// 多人对话：将角色加入场景
const isInScene = () => gameStore.presentRoleIds.includes(props.id);

const joinScene = async () => {
  if (isInScene()) return;
  try {
    const result = (await invoke("add_role_to_scene", { roleId: props.id })) as {
      success: boolean;
      message: string;
    };
    if (result.success) {
      gameStore.presentRoleIds.push(props.id);
      await gameStore.getOrCreateGameRole(props.id);
    }
    console.log("[CharacterCard] 角色加入场景:", result.message);
  } catch (error) {
    console.error("[CharacterCard] 角色加入场景失败:", error);
  }
};

// 多人对话：将角色移出场景
const leaveScene = async () => {
  if (!isInScene()) return;
  try {
    const result = (await invoke("remove_role_from_scene", { roleId: props.id })) as {
      success: boolean;
      message: string;
    };
    if (result.success) {
      gameStore.presentRoleIds = gameStore.presentRoleIds.filter((id) => id !== props.id);
    }
    console.log("[CharacterCard] 角色退场:", result.message);
  } catch (error) {
    console.error("[CharacterCard] 角色退场失败:", error);
  }
};

const openSettingsModal = () => (isSettingsModalVisible.value = true);
const closeSettingsModal = () => (isSettingsModalVisible.value = false);
const handleSettingsSaved = () => {
  emit("saved");
  void checkRelationReady();
};

// 关系就绪角标：与对话前的门用同一个后端判定。设置页保存关系后卡片会被复用，
// 只在 onMounted 查一次会一直显示旧角标，所以在下面几个时点重查。
const relationReady = ref(true);
async function checkRelationReady() {
  if (props.resourceMissing) return;
  try {
    const status = await invoke<{ ready: boolean }>("check_relation_ready", { roleId: props.id });
    relationReady.value = status.ready;
  } catch (error) {
    console.error("[CharacterCard] 检查关系就绪失败:", error);
  }
}
onMounted(() => void checkRelationReady());
// KeepAlive 缓存页重新激活
onActivated(() => void checkRelationReady());
// 设置面板从打开变为关闭：用户可能刚补完关系
watch(
  () => uiStore.showSettings,
  (open, wasOpen) => {
    if (wasOpen && !open) void checkRelationReady();
  },
);
// 切换当前玩家身份后判定结果会变
watch(
  () => gameStore.playerRoleId,
  () => void checkRelationReady(),
);
</script>

<style scoped>
/* 仅保留必要的动画定义，其余全部由 Tailwind 处理 */
.modal-enter-active,
.modal-leave-active {
  transition: all 0.4s cubic-bezier(0.16, 1, 0.3, 1);
}
.modal-enter-from,
.modal-leave-to {
  opacity: 0;
  transform: scale(0.95) translateY(10px);
}

/* 隐藏滚动条但允许滚动 */
.overflow-x-auto::-webkit-scrollbar,
.overflow-y-auto::-webkit-scrollbar {
  display: none;
}

.clothes-scroll {
  padding-bottom: 8px;
  scrollbar-width: thin;
  scrollbar-color: rgba(129, 140, 248, 0.55) rgba(255, 255, 255, 0.06);
}
.clothes-scroll::-webkit-scrollbar {
  display: block;
  height: 8px;
}
.clothes-scroll::-webkit-scrollbar-track {
  border-radius: 20px;
  background: rgba(255, 255, 255, 0.06);
}
.clothes-scroll::-webkit-scrollbar-thumb {
  border-radius: 20px;
  background-color: rgba(129, 140, 248, 0.55);
}
.clothes-scroll::-webkit-scrollbar-thumb:hover {
  background-color: rgba(129, 140, 248, 0.8);
}
</style>
