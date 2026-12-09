<template>
  <div class="space-y-5">
    <!-- 当前场景与操作 -->
    <div class="stage-card flex flex-wrap items-center gap-x-4 gap-y-3 px-4 py-3">
      <div class="min-w-0 flex-1 basis-48">
        <p class="text-xs text-(--muted)">{{ $t("settings.background.scene.current") }}</p>
        <p class="mt-0.5 truncate text-sm font-semibold text-(--stage-accent)">
          {{ currentSceneDisplay }}
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          class="stage-btn"
          :disabled="isBackgroundCategoryReadOnly"
          @click="triggerUpload"
        >
          <Upload :size="15" /> {{ $t("settings.background.scene.upload") }}
        </button>
        <button type="button" class="stage-btn" @click="showImageGeneration = true">
          <WandSparkles :size="15" /> {{ t("imageGeneration.open") }}
        </button>
        <button type="button" class="stage-btn-primary" @click="openCreateScene">
          <Plus :size="15" /> {{ $t("settings.background.scene.create") }}
        </button>
        <span class="mx-1 hidden h-5 border-s border-(--rule) sm:block" aria-hidden="true" />
        <button
          v-if="!isAndroid()"
          type="button"
          class="stage-icon-btn"
          :title="$t('settings.background.scene.openFolder')"
          :aria-label="$t('settings.background.scene.openFolder')"
          @click="handleOpenFolder"
        >
          <FolderOpen :size="16" />
        </button>
        <button
          type="button"
          class="stage-icon-btn"
          :title="$t('settings.background.sort.button')"
          :aria-label="$t('settings.background.sort.button')"
          @click="openSortModal"
        >
          <ArrowUpDown :size="16" />
        </button>
        <button
          type="button"
          class="stage-icon-btn"
          :title="$t('settings.background.scene.refreshTip')"
          :aria-label="$t('settings.background.scene.refresh')"
          @click="handleRefreshScenes"
        >
          <RefreshCw :size="16" />
        </button>
        <button
          type="button"
          class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-40"
          :title="$t('settings.background.scene.deleteCurrent')"
          :aria-label="$t('settings.background.scene.deleteCurrent')"
          :disabled="!currentScene"
          @click="deleteCurrentScene"
        >
          <Trash2 :size="16" />
        </button>
      </div>
    </div>

    <SceneCategoryBar
      v-model="currentBackgroundCategory"
      v-model:name="newCategoryName"
      :categories="backgroundCategories"
      :busy="categoryBusy"
      @create="createCategory"
      @delete="deleteCurrentCategory"
    />

    <p
      v-if="filteredScenes.length === 0"
      class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
    >
      {{ $t("settings.background.scene.categoryEmpty") }}
    </p>

    <!-- 场景卡片网格 -->
    <div v-else class="grid w-full grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-3">
      <SceneCard
        v-for="scene in paginatedScenes"
        :key="scene.id"
        :scene="scene"
        :selected="isSceneSelected(scene.id)"
        :favored="isFavored(scene.id)"
        @select="handleSceneClick"
        @edit="openEditScene"
        @delete="deleteSceneById"
        @toggle-favorite="handleToggleFavorite"
        @context-menu="openSceneContextMenu"
        @music="openSceneMusic"
      />
    </div>

    <AudioPickerModal
      :value="musicScene ? sceneBinding(musicScene.id) : null"
      :title="musicScene?.scene_name ?? ''"
      allow-ambient
      @close="musicScene = null"
      @save="(v) => musicScene && setBinding(bindingKey('scene', musicScene.id), v)"
    />

    <SceneContextMenu
      :visible="sceneMenu.visible"
      :x="sceneMenu.x"
      :y="sceneMenu.y"
      :scene="sceneMenu.scene"
      :categories="writableBackgroundCategories"
      @close="closeSceneContextMenu"
      @move="handleMoveScene"
    />

    <GlassPagination v-model="currentPage" :total-pages="totalPages" />

    <input
      ref="uploadInput"
      type="file"
      class="hidden"
      :accept="ALLOWED_BACKGROUND_EXTENSIONS.join(',')"
      @change="handleFileUpload"
    />
  </div>

  <SceneSortModal
    :show="showSortModal"
    :items="sortItems"
    :favored-ids="sortFavoredIds"
    @close="showSortModal = false"
    @save="handleSaveSortOrder"
  />
  <ImageGenerationDialog v-if="showImageGeneration" @close="showImageGeneration = false" />

  <SceneEditModal
    :show="showSceneEdit"
    :mode="editMode"
    :backgrounds="backgroundList"
    :initial-data="editInitialData"
    @close="showSceneEdit = false"
    @submit="submitScene"
    @upload="triggerUpload"
  />
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { useI18n } from "vue-i18n";
import {
  ArrowUpDown,
  FolderOpen,
  Plus,
  RefreshCw,
  Trash2,
  Upload,
  WandSparkles,
} from "@lucide/vue";
import SceneEditModal from "@/components/settings/scene/SceneEditModal.vue";
import { isAndroid } from "@/utils/platform";
import {
  clearEmptyScenes,
  moveSceneToCategory,
  type SceneInfo,
  type SceneLocationType,
} from "@/api/services/scene";
import { openBackgroundsFolder } from "@/api/services/background";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useSceneLibrary } from "@/composables/settings/useSceneLibrary";
import { useSceneFavorites } from "@/composables/settings/useSceneFavorites";
import {
  ALLOWED_BACKGROUND_EXTENSIONS,
  useBackgroundLibrary,
} from "@/composables/settings/useBackgroundLibrary";
import { ALL_CATEGORY, ROOT_CATEGORY, VIRTUAL_CATEGORY } from "@/constants/background-categories";
import SceneCard from "./SceneCard.vue";
import SceneCategoryBar from "./SceneCategoryBar.vue";
import SceneContextMenu from "./SceneContextMenu.vue";
import GlassPagination from "@/components/ui/GlassPagination.vue";
import SceneSortModal from "./SceneSortModal.vue";
import ImageGenerationDialog from "./ImageGenerationDialog.vue";
import AudioPickerModal from "@/components/settings/sound/AudioPickerModal.vue";
import {
  bindingKey,
  loadSmartMusicConfig,
  refreshAudioNames,
  setBinding,
  smartMusicConfig,
  type AudioBinding,
} from "@/composables/useSmartMusic";

// 场景音乐与环境音绑定（与声音设置里的智能音乐共用一份配置）
const musicScene = ref<SceneInfo | null>(null);
const sceneBinding = (id: string): AudioBinding =>
  smartMusicConfig.value.ambience.bindings[bindingKey("scene", id)] ?? { music: [], ambients: [] };
function openSceneMusic(scene: SceneInfo) {
  musicScene.value = scene;
}
void loadSmartMusicConfig();
void refreshAudioNames();

const showImageGeneration = ref(false);
let stopGenerationListener: (() => void) | undefined;
let disposed = false;
onMounted(() => {
  void listen("image-generation:completed", async () => {
    await refreshBackground();
    await fetchScenes();
  }).then((stop) => {
    if (disposed) stop();
    else stopGenerationListener = stop;
  });
});
onUnmounted(() => {
  disposed = true;
  stopGenerationListener?.();
});

const { t } = useI18n();
const gameStore = useGameStore();
const uiStore = useUIStore();
const dialogStore = useDialogStore();

const {
  scenes,
  showSceneEdit,
  editMode,
  editInitialData,
  currentScene,
  currentSceneDisplay,
  fetchScenes,
  isSceneSelected,
  handleSceneClick,
  openCreateScene,
  openEditScene,
  submitScene,
  deleteSceneById,
  deleteCurrentScene,
} = useSceneLibrary();

const { applySceneOrder, isFavored, toggleFavorite, loadFavored, saveOrder } = useSceneFavorites();

const {
  backgroundList,
  backgroundCategories,
  currentBackgroundCategory,
  newCategoryName,
  isBackgroundCategoryReadOnly,
  writableBackgroundCategories,
  categoryBusy,
  refreshBackground,
  createCategory,
  deleteCurrentCategory,
  uploadBackground,
} = useBackgroundLibrary({ onChanged: fetchScenes });

// ── 场景过滤 + 分页 ──
// 收藏置顶排序后的完整场景列表（再按背景分类过滤）
const orderedScenes = computed(() => applySceneOrder(scenes.value));

const filteredScenes = computed(() => {
  const category = currentBackgroundCategory.value;
  if (!category || category === ALL_CATEGORY) return orderedScenes.value;
  if (category === VIRTUAL_CATEGORY) {
    return orderedScenes.value.filter(
      (scene) => scene.plugin_id || (scene.source && scene.source !== "game"),
    );
  }
  return orderedScenes.value.filter((s) => {
    if (s.plugin_id || (s.source && s.source !== "game")) return false;
    return (s.category ?? ROOT_CATEGORY) === category;
  });
});

const ITEMS_PER_PAGE = 6;
const currentPage = ref(1);
const totalPages = computed(() =>
  Math.max(1, Math.ceil(filteredScenes.value.length / ITEMS_PER_PAGE)),
);
const paginatedScenes = computed(() => {
  const start = (currentPage.value - 1) * ITEMS_PER_PAGE;
  return filteredScenes.value.slice(start, start + ITEMS_PER_PAGE);
});
// 场景或切分类变化时回到第一页
watch([scenes, currentBackgroundCategory], () => {
  if (currentPage.value > totalPages.value) currentPage.value = totalPages.value;
});

// ── 收藏置顶 ──
function handleToggleFavorite(scene: SceneInfo): void {
  toggleFavorite(scene.id);
  scenes.value = applySceneOrder(scenes.value);
}

// ── 排序面板 ──
const showSortModal = ref(false);
const sortItems = ref<SceneInfo[]>([]);
const sortFavoredIds = ref<string[]>([]);

async function openSortModal(): Promise<void> {
  // 全局收藏与排序键是跨分类的，在子分类下保存会用当前子集覆盖全局，
  // 因此只允许在「全部」分类下调整全局排序。
  if (currentBackgroundCategory.value !== ALL_CATEGORY) {
    await dialogStore.alert(t("settings.background.sort.onlyAll"));
    return;
  }
  sortItems.value = filteredScenes.value.map((s) => ({ ...s }));
  sortFavoredIds.value = loadFavored();
  showSortModal.value = true;
}

function handleSaveSortOrder(ordered: SceneInfo[]): void {
  const favoredSet = new Set(loadFavored());
  saveOrder(
    ordered.filter((s) => favoredSet.has(s.id)).map((s) => s.id),
    ordered.filter((s) => !favoredSet.has(s.id)).map((s) => s.id),
  );
  showSortModal.value = false;
  scenes.value = applySceneOrder(scenes.value);
  uiStore.showSuccess({
    title: t("settings.background.sort.saved"),
    duration: 2000,
  });
}

// ── 上传背景 ──
const uploadInput = ref<HTMLInputElement | null>(null);

function triggerUpload(): void {
  if (isBackgroundCategoryReadOnly.value) return;
  uploadInput.value?.click();
}

async function handleFileUpload(event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  const file = target.files?.[0];
  if (!file) return;
  await uploadBackground(file);
  target.value = "";
}

// ── 右键菜单：移动到子分类 ──
const sceneMenu = ref<{
  visible: boolean;
  x: number;
  y: number;
  scene: SceneInfo | null;
}>({ visible: false, x: 0, y: 0, scene: null });

function openSceneContextMenu(scene: SceneInfo, event: MouseEvent): void {
  if (scene.source && scene.source !== "game") return;
  sceneMenu.value = { visible: true, x: event.clientX, y: event.clientY, scene };
}

function closeSceneContextMenu(): void {
  sceneMenu.value.visible = false;
}

/** 把场景的背景图片移动到目标子分类（子文件夹） */
async function handleMoveScene(category: string | null): Promise<void> {
  const scene = sceneMenu.value.scene;
  closeSceneContextMenu();
  if (!scene) return;
  if (!scene.background) {
    await dialogStore.alert(t("settings.background.scene.moveNoBackground"));
    return;
  }
  try {
    await moveSceneToCategory(scene.id, category);
    await refreshBackground();
    await fetchScenes();
    uiStore.showSuccess({
      title: t("settings.background.scene.movedTitle"),
      message: t("settings.background.scene.movedMsg", {
        name: scene.scene_name,
        category: category ?? t("settings.background.scene.moveToRoot"),
      }),
      duration: 3000,
    });
  } catch (e: any) {
    console.error("移动场景到分类失败:", e);
    uiStore.showError({
      title: t("settings.background.scene.moveFail"),
      message: e?.message || "",
    });
  }
}

// ── 刷新：删除空场景 + 刷新背景 + 刷新列表（合并为一个按钮）──
async function handleRefreshScenes(): Promise<void> {
  const confirmed = await dialogStore.confirm(t("settings.background.scene.refreshConfirm"));
  if (!confirmed) return;
  try {
    await clearEmptyScenes();
    await refreshBackground();
    await fetchScenes();
    uiStore.showSuccess({
      title: t("settings.background.scene.refreshDone"),
      message: t("settings.background.scene.refreshDoneMsg"),
      duration: 3000,
    });
  } catch (e: any) {
    console.error("刷新场景失败:", e);
    uiStore.showError({
      title: t("settings.background.scene.refreshFail"),
      message: e?.message || "",
    });
  }
}

async function handleOpenFolder(): Promise<void> {
  try {
    await openBackgroundsFolder();
  } catch (e: any) {
    uiStore.showError({
      title: t("settings.background.folder.errorTitle"),
      message: t("settings.background.folder.openFailed"),
    });
  }
}

onMounted(async () => {
  try {
    await refreshBackground();
  } catch (error) {
    console.error("加载背景图片失败", error);
  }

  await fetchScenes();

  // LLM 室内外标注完成：就地更新列表与当前场景，不整表重拉
  await listen<SceneLocationUpdatedPayload>("scene:location-updated", (event) => {
    const { id, location_type } = event.payload;
    const target = scenes.value.find((s) => s.id === id);
    if (target) target.location_type = location_type;
    if (gameStore.currentScene?.id === id && gameStore.currentScene) {
      gameStore.setCurrentScene({ ...gameStore.currentScene, location_type });
    }
  });
});

/** scene:location-updated 事件负载（后端 LLM 标注写回时广播） */
interface SceneLocationUpdatedPayload {
  id: string;
  location_type: SceneLocationType;
}
</script>
