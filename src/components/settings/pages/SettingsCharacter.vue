<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit pane="main" class="max-w-[1240px]" :title="$t('nav.character')">
      <template #lead>
        <Rabbit :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
      </template>

      <template #actions>
        <div class="flex shrink-0 items-center gap-1.5">
          <!-- 打开文件夹依赖桌面端文件管理器，移动端不提供 -->
          <button
            v-if="!isAndroid()"
            type="button"
            class="stage-icon-btn"
            :title="$t('settings.character.openFolder.button')"
            :aria-label="$t('settings.character.openFolder.button')"
            @click="openCharacterFolder"
          >
            <FolderOpen :size="17" />
          </button>
          <button
            type="button"
            class="stage-icon-btn disabled:pointer-events-none disabled:opacity-40"
            :title="$t('settings.character.refresh.title')"
            :aria-label="$t('settings.character.refresh.title')"
            :disabled="importing || refreshing"
            @click="refreshCharacters"
          >
            <RefreshCcw :size="17" :class="{ 'animate-spin': refreshing }" />
          </button>
          <button
            type="button"
            class="stage-btn"
            :title="$t('settings.character.workshop.enter')"
            @click="openCreativeWeb"
          >
            <Birdhouse :size="15" />
            <span class="hidden md:inline">{{ $t("settings.character.workshop.title") }}</span>
          </button>

          <!-- 导入：主按钮按当前策略导入，箭头选择同名冲突策略 -->
          <div ref="importRoot" class="relative flex">
            <button
              type="button"
              class="stage-btn-primary rounded-e-none pe-3"
              :title="$t('settings.character.import.title')"
              :disabled="importing"
              @click="handleImport"
            >
              <LoaderCircle v-if="importing" :size="15" class="animate-spin" />
              <PackageOpen v-else :size="15" />
              <span class="hidden md:inline">{{ $t("settings.character.shortcuts.import") }}</span>
            </button>
            <button
              type="button"
              class="stage-btn-primary rounded-s-none border-s border-(--stage-on-accent)/20 px-1.5"
              :title="$t('settings.character.import.conflictPolicy')"
              :aria-label="$t('settings.character.import.conflictPolicy')"
              :aria-expanded="importMenuOpen"
              :disabled="importing"
              @click="importMenuOpen = !importMenuOpen"
            >
              <ChevronDown :size="15" />
            </button>
            <div
              v-if="importMenuOpen"
              class="absolute top-full right-0 z-30 mt-1.5 min-w-48 rounded-xl border border-(--rule) bg-(--note) p-1.5 shadow-2xl"
            >
              <p class="px-2.5 py-1.5 text-xs font-semibold text-(--muted)">
                {{ $t("settings.character.import.conflictPolicy") }}
              </p>
              <button
                v-for="policy in IMPORT_POLICIES"
                :key="policy.key"
                type="button"
                class="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-white/10"
                @click="importWithPolicy(policy.key)"
              >
                <Check
                  :size="14"
                  class="shrink-0 text-(--stage-accent)"
                  :class="{ invisible: conflictPolicy !== policy.key }"
                />
                {{ $t(policy.label) }}
              </button>
            </div>
          </div>
        </div>
      </template>

      <div class="space-y-8">
        <GlassSection
          :title="$t('settings.character.list.title')"
          :desc="$t('settings.character.list.desc')"
          bare
        >
          <div class="space-y-5">
            <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
              <CharacterCard
                v-for="character in characters"
                :key="character.id"
                :id="character.id"
                :avatar="character.avatar"
                :name="character.name"
                :title="character.title"
                :subName="character.subName"
                :info="character.info"
                :clothes="character.clothes || []"
                :resource-folder="character.resourceFolder"
                :resource-missing="character.resourceMissing"
                :source="character.source"
                :favored="favoredCharacterIds.includes(character.id)"
                @saved="handleSettingsSaved"
                @favoredChange="handleCharacterFavoriteChange"
              />
              <button
                v-if="currentPage === totalPages"
                type="button"
                class="flex min-h-44 flex-col items-center justify-center gap-3 rounded-xl border border-dashed border-white/25 text-(--muted) transition-colors hover:border-(--stage-accent)/70 hover:bg-white/5 hover:text-(--ink)"
                @click="newCharacterVisible = true"
              >
                <span class="grid size-12 place-items-center rounded-full bg-white/5">
                  <Plus :size="24" />
                </span>
                <span class="text-sm font-semibold">{{ $t("settings.character.new.title") }}</span>
              </button>
            </div>

            <GlassPagination v-model="currentPage" :total-pages="totalPages" />
          </div>
        </GlassSection>

        <!-- 我的身份：换身份 = 开一段新对话（本局已开始则不能原地换） -->
        <GlassSection
          :title="$t('settings.identity.title')"
          :desc="$t('settings.identity.hint')"
          bare
        >
          <div class="space-y-4">
            <p
              v-if="identityScriptBlocked"
              class="flex items-center gap-2 rounded-xl border border-amber-300/30 bg-amber-500/10 px-4 py-2.5 text-sm text-amber-200"
            >
              <Lock :size="15" class="shrink-0" />
              {{ $t("settings.identity.scriptBlocked") }}
            </p>

            <p v-if="identityLoading" class="py-6 text-center text-sm text-(--muted)">
              {{ $t("settings.shared.loading") }}
            </p>

            <template v-else>
              <!-- 当前身份 -->
              <div
                v-if="currentIdentity"
                class="stage-card relative flex flex-wrap items-start gap-4 overflow-hidden border-(--stage-accent)/50! py-4 ps-6 pe-4 md:py-5 md:ps-7 md:pe-5"
              >
                <span
                  class="absolute inset-y-0 left-0 w-1.5 bg-(--stage-accent)"
                  aria-hidden="true"
                />
                <div class="min-w-0 flex-1 basis-60">
                  <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                    <span class="truncate text-2xl font-bold tracking-wide">
                      {{ currentIdentity.name }}
                    </span>
                    <span
                      class="rounded-full bg-(--stage-accent) px-2 py-0.5 text-[11px] font-semibold text-(--stage-on-accent)"
                    >
                      {{ $t("settings.identity.current") }}
                    </span>
                  </div>
                  <p v-if="currentIdentity.subtitle" class="mt-0.5 truncate text-sm text-(--muted)">
                    {{ currentIdentity.subtitle }}
                  </p>
                  <p
                    v-if="currentIdentity.prompt"
                    class="mt-2 line-clamp-3 text-xs leading-relaxed text-(--muted)"
                    :title="currentIdentity.prompt"
                  >
                    {{ currentIdentity.prompt }}
                  </p>
                  <p class="mt-2 text-xs text-(--muted)/80">
                    {{
                      $t("settings.identity.relationCount", { n: currentIdentity.relation_count })
                    }}
                  </p>
                </div>
                <button
                  type="button"
                  class="stage-btn shrink-0"
                  @click="openIdentityEditor(currentIdentity.role_id)"
                >
                  <Pencil :size="14" />
                  {{ $t("settings.identity.edit") }}
                </button>
              </div>

              <p
                v-if="!identities.length"
                class="rounded-xl border border-dashed border-(--rule) px-6 py-6 text-center text-sm text-(--muted)"
              >
                {{ $t("settings.identity.empty") }}
              </p>

              <!-- 其他身份 -->
              <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
                <article
                  v-for="item in pagedIdentities"
                  :key="item.role_id"
                  class="stage-card flex flex-col gap-3 p-4 transition-colors hover:border-white/30"
                >
                  <div class="flex items-start gap-3">
                    <div class="min-w-0 flex-1">
                      <p class="truncate text-base font-semibold">{{ item.name }}</p>
                      <p v-if="item.subtitle" class="truncate text-xs text-(--muted)">
                        {{ item.subtitle }}
                      </p>
                    </div>
                    <button
                      type="button"
                      class="stage-icon-btn -me-1.5 -mt-1 size-7"
                      :title="$t('settings.identity.edit')"
                      :aria-label="$t('settings.identity.edit')"
                      @click="openIdentityEditor(item.role_id)"
                    >
                      <Pencil :size="14" />
                    </button>
                  </div>
                  <p
                    v-if="item.prompt"
                    class="line-clamp-2 text-[11px] leading-relaxed text-(--muted)"
                    :title="item.prompt"
                  >
                    {{ item.prompt }}
                  </p>
                  <div class="mt-auto flex items-center gap-2 border-t border-(--rule) pt-3">
                    <span class="me-auto text-[11px] text-(--muted)/80">
                      {{ $t("settings.identity.relationCount", { n: item.relation_count }) }}
                    </span>
                    <button
                      type="button"
                      class="stage-btn px-2.5 py-1 text-xs"
                      :disabled="identityScriptBlocked"
                      @click="startNewGame(item)"
                    >
                      {{ $t("settings.identity.newGame") }}
                    </button>
                    <button
                      type="button"
                      class="stage-btn-primary px-3 py-1 text-xs"
                      :disabled="identityScriptBlocked"
                      @click="switchIdentity(item)"
                    >
                      {{ $t("settings.identity.switch") }}
                    </button>
                  </div>
                </article>

                <button
                  v-if="identityPage === identityTotalPages"
                  type="button"
                  class="flex min-h-32 items-center justify-center gap-2 rounded-xl border border-dashed border-white/25 text-sm font-semibold text-(--muted) transition-colors hover:border-(--stage-accent)/70 hover:bg-white/5 hover:text-(--ink)"
                  @click="openIdentityEditor(null)"
                >
                  <Plus :size="18" />
                  {{ $t("settings.identity.create") }}
                </button>
              </div>

              <GlassPagination v-model="identityPage" :total-pages="identityTotalPages" />
            </template>
          </div>
        </GlassSection>
      </div>
    </GlassSplit>

    <!-- 转场描述弹窗：退场/出场方式都可留空；留空则该句描述旁白完全不生成，
         「离开了/加入了对话」与离场注记照常生成（只影响当前存档） -->
    <Teleport to="body">
      <div
        v-if="transitionTarget"
        class="glass-stage fixed inset-0 z-[1200] flex items-center justify-center bg-black/50 p-4 backdrop-blur-sm"
      >
        <div
          class="w-full max-w-md rounded-2xl border border-(--rule) bg-(--note) p-5 text-(--ink) shadow-2xl"
        >
          <h3 class="text-base font-semibold">
            {{ $t("settings.identity.transition.title", { name: transitionTarget.name }) }}
          </h3>
          <p class="mt-1 text-xs leading-relaxed text-(--muted)">
            {{ $t("settings.identity.transition.hint") }}
          </p>

          <label class="mt-4 flex flex-col gap-1.5">
            <span class="text-xs font-medium text-(--muted)">{{
              $t("settings.identity.transition.exitLabel")
            }}</span>
            <input
              v-model="transitionExit"
              maxlength="200"
              class="stage-field py-2"
              :placeholder="$t('settings.identity.transition.exitPlaceholder')"
            />
          </label>
          <label class="mt-3 flex flex-col gap-1.5">
            <span class="text-xs font-medium text-(--muted)">{{
              $t("settings.identity.transition.enterLabel")
            }}</span>
            <input
              v-model="transitionEnter"
              maxlength="200"
              class="stage-field py-2"
              :placeholder="$t('settings.identity.transition.enterPlaceholder')"
            />
          </label>

          <div class="mt-5 flex flex-wrap justify-end gap-2">
            <button
              type="button"
              class="stage-btn"
              :disabled="transitionBusy"
              @click="transitionTarget = null"
            >
              {{ $t("settings.identity.transition.cancel") }}
            </button>
            <button
              type="button"
              class="stage-btn"
              :disabled="transitionBusy"
              @click="confirmSwitchIdentity(false)"
            >
              {{ $t("settings.identity.transition.skip") }}
            </button>
            <button
              type="button"
              class="stage-btn-primary"
              :disabled="transitionBusy"
              @click="confirmSwitchIdentity(true)"
            >
              {{ $t("settings.identity.transition.confirm") }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>

    <RoleArchiveProgress />
    <NewCharacterModal
      :visible="newCharacterVisible"
      @close="newCharacterVisible = false"
      @created="handleCreated"
    />
    <PlayerIdentityModal
      :visible="identityEditorVisible"
      :identity-role-id="identityEditingRoleId"
      :targets="relationTargets"
      @close="identityEditorVisible = false"
      @saved="onIdentitySaved"
    />
    <SettingsCharacterInfo
      :visible="createdEditorVisible"
      :role-id="createdCharacter?.character_id ?? null"
      :title="createdCharacter?.title"
      source="game"
      @close="closeCreatedEditor"
      @loaded="onGuideEditorLoaded"
      @saved="handleSettingsSaved"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, useTemplateRef, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import {
  Birdhouse,
  Check,
  ChevronDown,
  FolderOpen,
  LoaderCircle,
  Lock,
  PackageOpen,
  Pencil,
  Plus,
  Rabbit,
  RefreshCcw,
} from "@lucide/vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { invoke } from "@tauri-apps/api/core";

import CharacterCard from "../../ui/Menu/CharacterCard.vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import GlassPagination from "@/components/ui/GlassPagination.vue";
import { characterGetAll, type CreatedCharacter } from "../../../api/services/character";
import type { RelationTargetOption } from "../../../composables/useRelationEditor";
import {
  listPlayerIdentities,
  setCurrentPlayerIdentity,
  startNewGameWithIdentity,
  roleKey,
  type PlayerIdentitySummary,
} from "../../../api/services/player-identity";
import { applyWebInitData } from "../../../stores/modules/game/actions";
import NewCharacterModal from "../character/NewCharacterModal.vue";
import PlayerIdentityModal from "../character/PlayerIdentityModal.vue";
import SettingsCharacterInfo from "./SettingsCharacterInfo.vue";
import {
  getCharacterFavorites,
  saveCharacterFavorites,
} from "../../../api/services/character-favorites";
import { useRoleImportExport } from "../../../composables/useRoleImportExport";
import type { ConflictPolicy } from "../../../api/services/role-archive";
import { useGameStore } from "../../../stores/modules/game";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { useDialogStore } from "../../../stores/modules/ui/dialog";
import { useRoleArchiveStore } from "../../../stores/modules/ui/role-archive";
import type { Character as ApiCharacter, Clothes } from "../../../types";
import { isAndroid } from "@/utils/platform";
import RoleArchiveProgress from "@/components/ui/RoleArchiveProgress.vue";

interface CharacterCardData {
  id: number;
  title: string;
  info: string;
  avatar: string;
  name: string;
  subName: string;
  clothes?: Clothes[];
  resourceFolder?: string;
  resourceMissing?: boolean;
  source?: string | null;
}

const characters = ref<CharacterCardData[]>([]);
const newCharacterVisible = ref(false);
const createdEditorVisible = ref(false);
const createdCharacter = ref<CreatedCharacter>();
async function handleCreated(character: CreatedCharacter) {
  createdCharacter.value = character;
  createdEditorVisible.value = true;
  await fetchCharacters();
  const index = allCharacters.value.findIndex((item) => item.id === character.character_id);
  if (index >= 0) paginate(Math.floor(index / PAGE_SIZE) + 1);
}
const allCharacters = ref<CharacterCardData[]>([]);
const currentPage = ref(1);
const totalPages = ref(1);
const favoredCharacterIds = ref<number[]>([]);
const PAGE_SIZE = 6;
const FETCH_ALL_PAGE_SIZE = 1000;

async function loadCharacterFavorites(): Promise<void> {
  try {
    favoredCharacterIds.value = await getCharacterFavorites();
  } catch (error) {
    console.error("读取角色收藏失败:", error);
    favoredCharacterIds.value = [];
  }
}

function paginate(page: number): void {
  // 新建空位占一个卡片位置，始终排在全部角色之后。
  const pages = Math.max(1, Math.ceil((allCharacters.value.length + 1) / PAGE_SIZE));
  totalPages.value = pages;
  currentPage.value = Math.min(Math.max(page, 1), pages);
  const start = (currentPage.value - 1) * PAGE_SIZE;
  characters.value = allCharacters.value.slice(start, start + PAGE_SIZE);
}
function applyCharacterFavoriteOrder(): void {
  const favoredSet = new Set(favoredCharacterIds.value);
  const favoredCharacters = favoredCharacterIds.value
    .map((id) => allCharacters.value.find((character) => character.id === id))
    .filter((character): character is CharacterCardData => Boolean(character));
  const others = allCharacters.value.filter((character) => !favoredSet.has(character.id));
  allCharacters.value = [...favoredCharacters, ...others];
  paginate(currentPage.value);
}

async function handleCharacterFavoriteChange(characterId: number): Promise<void> {
  const previous = favoredCharacterIds.value;
  const next = previous.includes(characterId)
    ? previous.filter((id) => id !== characterId)
    : [...previous, characterId];
  favoredCharacterIds.value = next;
  applyCharacterFavoriteOrder();

  try {
    await saveCharacterFavorites(next);
  } catch (error) {
    console.error("保存角色收藏失败:", error);
    favoredCharacterIds.value = previous;
    applyCharacterFavoriteOrder();
  }
}
const gameStore = useGameStore();
const uiStore = useUIStore();
const router = useRouter();
const dialogStore = useDialogStore();
const { t } = useI18n();

const mapCharacter = (char: ApiCharacter): CharacterCardData => {
  return {
    id: parseInt(char.character_id),
    title: char.title,
    name: char.name,
    subName: char.sub_name,
    info: char.info || t("settings.character.list.noDesc"),
    avatar: char.avatar_path ? convertFileSrc(char.avatar_path) : "",
    clothes: char.clothes
      ? char.clothes.map((clothes: Clothes) => ({
          title: clothes.title,
          avatar: clothes.avatar ? convertFileSrc(clothes.avatar) : "",
        }))
      : [],
    resourceFolder: char.resource_folder,
    resourceMissing: Boolean(char.resource_missing),
    source: char.source,
  };
};

const fetchCharacters = async (): Promise<void> => {
  try {
    const result = await characterGetAll(1, FETCH_ALL_PAGE_SIZE);
    allCharacters.value = result.items.map(mapCharacter);
    applyCharacterFavoriteOrder();
  } catch (error) {
    console.error("获取角色列表失败:", error);
    allCharacters.value = [];
    characters.value = [];
    totalPages.value = 1;
  }
};

const loadCharacters = async (): Promise<void> => {
  await loadCharacterFavorites();
  await fetchCharacters();
};

watch(currentPage, (page) => paginate(page));

const { pickAndImport, rescan } = useRoleImportExport();

const conflictPolicy = ref<ConflictPolicy>("rename");

const refreshing = ref(false);
const refreshCharacters = async (): Promise<void> => {
  refreshing.value = true;
  try {
    await rescan();
  } catch (e) {
    console.error("刷新角色列表失败:", e);
  }
  await loadCharacters();
  refreshing.value = false;
};

const openCreativeWeb = (): void => {
  // 创意工坊已回到设置页，直接切到对应标签
  uiStore.setSettingsTab("workshop");
};

const handleImport = async () => {
  await pickAndImport(conflictPolicy.value);
  // After import dialog closes (success or cancel), refresh list
  await refreshCharacters();
};

const openCharacterFolder = async () => {
  await invoke("open_characters_folder");
};

const handleSettingsSaved = () => {
  refreshCharacters();
};

/** 导入进行中（后端解压），禁用刷新与再次导入 */
const roleArchiveStore = useRoleArchiveStore();
const importing = computed(() => roleArchiveStore.import.phase === "running");

const IMPORT_POLICIES: { key: ConflictPolicy; label: string }[] = [
  { key: "rename", label: "settings.character.import.policyRename" },
  { key: "skip", label: "settings.character.import.policySkip" },
  { key: "overwrite", label: "settings.character.import.policyOverwrite" },
];

/** 导入策略菜单：选中即按该策略导入，并记为下次默认 */
const importMenuOpen = ref(false);
const importRoot = useTemplateRef<HTMLElement>("importRoot");
const onImportOutsideClick = (e: MouseEvent) => {
  if (!importRoot.value?.contains(e.target as Node)) importMenuOpen.value = false;
};
watch(importMenuOpen, (open) => {
  if (open) document.addEventListener("click", onImportOutsideClick);
  else document.removeEventListener("click", onImportOutsideClick);
});
onUnmounted(() => document.removeEventListener("click", onImportOutsideClick));

async function importWithPolicy(policy: ConflictPolicy): Promise<void> {
  importMenuOpen.value = false;
  conflictPolicy.value = policy;
  await handleImport();
}

const identities = ref<PlayerIdentitySummary[]>([]);
const identityLoading = ref(false);
const identityEditorVisible = ref(false);
const identityEditingRoleId = ref<number | null>(null);

/** 关系目标：全部角色（不只当前分页）+ 我的身份；值统一为目标角色 id */
const relationTargets = computed<RelationTargetOption[]>(() => [
  ...allCharacters.value
    .filter((c) => !!c.resourceFolder)
    .map((c) => ({
      value: roleKey(c.id),
      label: c.name,
      group: t("settings.identity.targetAi"),
      kind: "ai" as const,
    })),
  ...identities.value.map((i) => ({
    value: roleKey(i.role_id),
    label: i.name,
    group: t("settings.identity.targetMe"),
    kind: "player" as const,
  })),
]);

const IDENTITY_PAGE_SIZE = 6;
const identityPage = ref(1);

const currentIdentity = computed(() => identities.value.find((item) => item.is_current) ?? null);
const otherIdentities = computed(() => identities.value.filter((item) => !item.is_current));

// 新建身份占一个卡片位置，始终排在最后
const identityTotalPages = computed(() =>
  Math.max(1, Math.ceil((otherIdentities.value.length + 1) / IDENTITY_PAGE_SIZE)),
);

const pagedIdentities = computed(() => {
  const start = (identityPage.value - 1) * IDENTITY_PAGE_SIZE;
  return otherIdentities.value.slice(start, start + IDENTITY_PAGE_SIZE);
});

const changeIdentityPage = (page: number) => {
  identityPage.value = Math.min(Math.max(page, 1), identityTotalPages.value);
};

/** 剧本进行中不允许换身份；权威判断在后端 guard，这里只是提前禁用按钮。 */
const identityScriptBlocked = computed(() => !!gameStore.runningScript);

const loadIdentities = async (): Promise<void> => {
  identityLoading.value = true;
  try {
    identities.value = await listPlayerIdentities();
    identityPage.value = Math.min(identityPage.value, identityTotalPages.value);
  } catch (e) {
    console.error("获取身份列表失败:", e);
    identities.value = [];
  } finally {
    identityLoading.value = false;
  }
};

const openIdentityEditor = (roleId: number | null) => {
  identityEditingRoleId.value = roleId;
  identityEditorVisible.value = true;
};

const onIdentitySaved = async (roleId?: number) => {
  identityEditorVisible.value = false;
  await loadIdentities();
  // 新建的身份可能落在后面的分页，直接翻到它所在的页
  const index = roleId ? otherIdentities.value.findIndex((item) => item.role_id === roleId) : -1;
  if (index >= 0) changeIdentityPage(Math.floor(index / IDENTITY_PAGE_SIZE) + 1);
};

/** 换身份后半程的公共收尾：应用初始化数据、刷新身份列表、成功提示、在主菜单时回聊天页 */
const finishIdentityChange = async (
  gameInfo: Awaited<ReturnType<typeof setCurrentPlayerIdentity>>,
  title: string,
  message: string,
  exitStory = false,
) => {
  applyWebInitData(gameStore.$state, gameInfo);
  if (exitStory) gameStore.exitStoryMode();
  await loadIdentities();
  uiStore.showSuccess({ title, message });
  if (router.currentRoute.value.path === "/") {
    uiStore.showSettings = false;
    router.push("/chat");
  }
};

const startNewGame = async (item: PlayerIdentitySummary) => {
  const confirmed = await dialogStore.confirm(
    t("settings.identity.newGameConfirm", { name: item.name }),
  );
  if (!confirmed) return;
  try {
    const gameInfo = await startNewGameWithIdentity(item.role_id);
    await finishIdentityChange(
      gameInfo,
      t("settings.identity.newGameDoneTitle"),
      t("settings.identity.newGameDoneMsg", { name: item.name }),
      true,
    );
  } catch (e: any) {
    uiStore.showError({
      title: t("settings.identity.newGameFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.identity.newGameFailTitle"),
    });
  }
};

/** 转场描述弹窗：确认切换后、执行前，让用户（可选地）描述退场/出场方式（都可留空） */
const transitionTarget = ref<PlayerIdentitySummary | null>(null);
const transitionExit = ref("");
const transitionEnter = ref("");
const transitionBusy = ref(false);

const switchIdentity = async (item: PlayerIdentitySummary) => {
  const confirmed = await dialogStore.confirm(
    t("settings.identity.switchConfirm", { name: item.name }),
  );
  if (!confirmed) return;
  transitionExit.value = "";
  transitionEnter.value = "";
  transitionTarget.value = item;
};

const confirmSwitchIdentity = async (withDesc: boolean) => {
  const item = transitionTarget.value;
  if (!item || transitionBusy.value) return;
  transitionBusy.value = true;
  try {
    const gameInfo = await setCurrentPlayerIdentity(
      item.role_id,
      withDesc ? transitionExit.value : "",
      withDesc ? transitionEnter.value : "",
    );
    transitionTarget.value = null;
    await finishIdentityChange(
      gameInfo,
      t("settings.identity.switchDoneTitle"),
      t("settings.identity.switchDoneMsg", { name: item.name }),
    );
  } catch (e: any) {
    uiStore.showError({
      title: t("settings.identity.switchFailTitle"),
      message: typeof e === "string" ? e : e.message || t("settings.identity.switchFailTitle"),
    });
  } finally {
    transitionBusy.value = false;
  }
};

onMounted(() => {
  loadCharacters();
  loadIdentities();
});

watch(
  () => gameStore.mainRoleId,
  () => {
    currentPage.value = 1;
    loadCharacters();
  },
);

// 换角色会按角色卡自动切换当前身份，列表的「当前使用」标记要跟着刷新
watch(
  () => gameStore.playerRoleId,
  () => void loadIdentities(),
);

function scrollToRelationAnchor(id: string, attempts = 20): boolean {
  const el = document.getElementById(id);
  if (el) {
    el.scrollIntoView({ behavior: "smooth", block: "center" });
    return true;
  }
  if (attempts > 0) setTimeout(() => scrollToRelationAnchor(id, attempts - 1), 100);
  return false;
}

/** 关系引导要定位的区块；编辑器装载完成后消费，避免滚到空表单 */
const pendingGuideAnchor = ref<string | null>(null);

function tryScrollGuide() {
  const id = pendingGuideAnchor.value;
  if (!id) return;
  if (scrollToRelationAnchor(id)) pendingGuideAnchor.value = null;
}

function onGuideEditorLoaded() {
  void nextTick(tryScrollGuide);
}

function closeCreatedEditor() {
  createdEditorVisible.value = false;
  pendingGuideAnchor.value = null;
}

// 关系门「去填写」的意图：由聊天页写入，这里定位到对应编辑位置后清空
watch(
  () => uiStore.pendingRelationGuide,
  async (guide) => {
    if (!guide) return;
    if (guide.kind === "role") {
      // 首次进入设置页时角色列表可能还没回来，先等它，否则标题和目录名都拿不到
      if (!allCharacters.value.length) await loadCharacters();
      const target = allCharacters.value.find((c) => c.id === guide.roleId);
      createdCharacter.value = {
        character_id: guide.roleId,
        title: target?.title ?? gameStore.getGameRole(guide.roleId)?.roleName ?? "",
        resource_folder: target?.resourceFolder ?? "",
      };
      pendingGuideAnchor.value = "relation-block-role";
      createdEditorVisible.value = true;
      await nextTick();
      tryScrollGuide();
    } else {
      await loadIdentities();
      const identityRoleId =
        gameStore.playerRoleId ??
        identities.value.find((item) => item.is_current)?.role_id ??
        identities.value[0]?.role_id ??
        null;
      openIdentityEditor(identityRoleId);
      pendingGuideAnchor.value = "relation-block-identity";
      await nextTick();
      tryScrollGuide();
    }
    uiStore.setPendingRelationGuide(null);
  },
  { immediate: true },
);
</script>
