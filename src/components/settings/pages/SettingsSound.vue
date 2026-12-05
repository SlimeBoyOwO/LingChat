<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit
      class="max-w-[1240px]"
      :pane="uiStore.isNarrowScreen ? (narrowView === 'menu' ? 'index' : 'main') : undefined"
      :title="paneTitle"
      :subtitle="$t(`settings.sound.sections.${section}.desc`)"
    >
      <template #index>
        <h2 class="font-journal flex items-center gap-2 text-lg font-bold tracking-wide md:text-xl">
          <Volume2 :size="20" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
          {{ $t("nav.sound") }}
        </h2>

        <nav
          class="mt-5 flex flex-col gap-0.5 border-t border-(--rule) pt-3"
          :aria-label="$t('nav.sound')"
        >
          <button
            v-for="item in SECTIONS"
            :key="item.key"
            type="button"
            class="stage-nav-item"
            :aria-current="section === item.key ? 'page' : undefined"
            @click="openSection(item.key)"
          >
            <component :is="item.icon" :size="16" class="shrink-0" />
            <span class="truncate">{{ $t(`settings.sound.sections.${item.key}.title`) }}</span>
          </button>

          <!-- 智能音乐的分类作为二级目录 -->
          <button
            type="button"
            class="stage-nav-item aria-[current=true]:text-(--ink)"
            :aria-current="section === 'smart' ? 'true' : undefined"
            @click="openSection('smart')"
          >
            <Wand2 :size="16" class="shrink-0" />
            <span class="truncate">{{ $t("settings.sound.sections.smart.title") }}</span>
          </button>
          <div class="ms-5 flex flex-col gap-0.5 border-s border-(--rule) ps-2">
            <button
              v-for="tab in SMART_TABS"
              :key="tab.key"
              type="button"
              class="stage-nav-item py-2"
              :aria-current="section === 'smart' && smartTab === tab.key ? 'page' : undefined"
              @click="openSmartTab(tab.key)"
            >
              <span class="truncate">{{ $t(tab.label) }}</span>
            </button>
          </div>
        </nav>
      </template>

      <template #lead>
        <button
          v-if="uiStore.isNarrowScreen"
          type="button"
          class="stage-icon-btn -ms-1"
          :aria-label="$t('common.back')"
          @click="narrowView = 'menu'"
        >
          <ChevronLeft :size="20" />
        </button>
      </template>

      <template v-if="section === 'smart'" #actions>
        <Toggle
          :checked="smartMusicConfig.enabled"
          :title="$t('settings.sound.smart.enabledDesc')"
          @change="(v: boolean) => (smartMusicConfig.enabled = v)"
        />
      </template>

      <!-- 基础设置 -->
      <div v-if="section === 'basic'" class="space-y-7">
        <section>
          <h3 class="stage-caption">{{ $t("settings.sound.groups.output") }}</h3>
          <div class="stage-list">
            <GlassRow
              :title="$t('settings.sound.device.title')"
              :desc="
                audioOutputSupported ? currentDeviceLabel : $t('settings.sound.device.unsupported')
              "
              stack
            >
              <div v-if="audioOutputSupported" class="space-y-2">
                <div class="flex flex-wrap items-stretch gap-2">
                  <select
                    :value="currentDeviceId"
                    class="stage-field max-w-96 min-w-48 flex-1 cursor-pointer py-2"
                    :title="$t('settings.sound.device.selectTitle')"
                    @change="onOutputDeviceChange"
                  >
                    <option value="">{{ $t("settings.sound.device.systemDefault") }}</option>
                    <option v-for="d in outputDevices" :key="d.deviceId" :value="d.deviceId">
                      {{ d.label
                      }}{{ d.isDefault ? $t("settings.sound.device.currentDefault") : "" }}
                    </option>
                  </select>
                  <button
                    v-if="!labelsAvailable"
                    type="button"
                    class="stage-btn"
                    @click="requestDeviceLabelsAndRefresh"
                  >
                    <ScanLine :size="15" />
                    {{
                      permissionDenied
                        ? $t("settings.sound.device.retryLabels")
                        : $t("settings.sound.device.getLabels")
                    }}
                  </button>
                </div>
                <p v-if="!labelsAvailable && permissionDenied" class="text-xs text-(--earned)">
                  {{ $t("settings.sound.device.labelsDenied") }}
                </p>
              </div>
            </GlassRow>
          </div>
        </section>

        <section>
          <h3 class="stage-caption">{{ $t("settings.sound.groups.volume") }}</h3>
          <div class="stage-list">
            <GlassRow :title="$t('settings.sound.volume.character')" stack>
              <Slider v-model="characterVolume" @change="updateCharacterVolume">
                {{ $t("settings.sound.slider.weakStrong") }}
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.sound.volume.bubble')" stack>
              <Slider v-model="bubbleVolume" @change="updateBubbleVolume">
                {{ $t("settings.sound.slider.weakStrong") }}
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.sound.volume.background')" stack>
              <Slider v-model="backgroundVolume" @change="updateBackgroundVolume">
                {{ $t("settings.sound.slider.weakStrong") }}
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.sound.volume.achievement')" stack>
              <Slider v-model="achievementVolume" @change="updateAchievementVolume">
                {{ $t("settings.sound.slider.weakStrong") }}
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.sound.volume.ambient')" stack>
              <Slider v-model="ambientVolume" @change="updateAmbientVolume">
                {{ $t("settings.sound.slider.weakStrong") }}
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.sound.test.title')">
              <div class="flex flex-wrap gap-2">
                <button type="button" class="stage-btn" @click="playCharacterTestSound">
                  <MicVocal :size="15" /> {{ $t("settings.sound.test.character") }}
                </button>
                <button type="button" class="stage-btn" @click="playBubbleTestSound">
                  <MessageCircle :size="15" /> {{ $t("settings.sound.test.bubble") }}
                </button>
                <button type="button" class="stage-btn" @click="playAchievementTestSound">
                  <Trophy :size="15" /> {{ $t("settings.sound.test.achievement") }}
                </button>
              </div>
            </GlassRow>
          </div>
        </section>

        <div class="stage-list">
          <GlassRow
            :title="$t('settings.text.voiceSound.title')"
            :desc="$t('settings.text.voiceSound.desc')"
          >
            <Toggle
              :checked="settingsStore.audio.chatEffectSound"
              @change="(v: boolean) => settingsStore.update('audio.chatEffectSound', v)"
            />
          </GlassRow>
        </div>
      </div>

      <!-- 音乐与环境音 -->
      <div v-else-if="section === 'library'" class="space-y-7">
        <section>
          <h3 class="stage-caption">{{ $t("settings.sound.bgm.title") }}</h3>
          <div class="stage-list">
            <!-- 播放控制 -->
            <div class="flex flex-wrap items-center gap-3 px-4 py-3.5 md:px-5">
              <Music :size="18" class="shrink-0 text-(--stage-accent)" />
              <div class="min-w-0 flex-1 basis-40">
                <p class="truncate text-sm font-medium">{{ currentMusicName }}</p>
                <p class="mt-0.5 text-xs text-(--muted)">{{ modeText[uiStore.bgMusicMode] }}</p>
              </div>
              <div class="flex shrink-0 gap-2">
                <button type="button" class="stage-btn-primary" @click="handlePlayPause">
                  <Play v-if="uiStore.bgMusicPaused" :size="15" />
                  <Pause v-else :size="15" />
                  {{ playPauseButtonText }}
                </button>
                <button type="button" class="stage-btn" @click="handleStop">
                  <Square :size="13" /> {{ $t("settings.sound.bgm.stop") }}
                </button>
                <button
                  type="button"
                  class="stage-btn px-2.5"
                  :title="modeText[uiStore.bgMusicMode]"
                  :aria-label="modeText[uiStore.bgMusicMode]"
                  @click="togglePlaybackMode"
                >
                  <Repeat1 v-if="uiStore.bgMusicMode === 'loop-single'" :size="16" />
                  <Repeat v-else-if="uiStore.bgMusicMode === 'loop-list'" :size="16" />
                  <Shuffle v-else :size="16" />
                </button>
              </div>
            </div>

            <!-- 分类（子文件夹 = 子分类） -->
            <div class="flex flex-wrap items-center gap-2 px-4 py-3 md:px-5">
              <div class="stage-segment">
                <button
                  type="button"
                  :aria-pressed="currentMusicCategory === '全部'"
                  @click="currentMusicCategory = '全部'"
                >
                  {{ $t("settings.sound.bgm.categoryAll") }}
                </button>
                <button
                  v-for="cat in musicCategories"
                  :key="cat"
                  type="button"
                  :aria-pressed="currentMusicCategory === cat"
                  @click="currentMusicCategory = cat"
                >
                  {{ cat }}
                </button>
              </div>
              <div class="ms-auto flex flex-wrap items-center gap-2">
                <input
                  v-model="newMusicCategoryName"
                  :placeholder="$t('settings.sound.bgm.categoryNamePlaceholder')"
                  class="stage-field w-32 py-1.5"
                  @keyup.enter="handleCreateMusicCategory"
                />
                <button
                  type="button"
                  class="stage-btn px-2.5"
                  :title="$t('settings.sound.bgm.categoryAdd')"
                  :aria-label="$t('settings.sound.bgm.categoryAdd')"
                  @click="handleCreateMusicCategory"
                >
                  <FolderPlus :size="15" />
                </button>
                <button
                  v-if="currentMusicCategory !== '全部' && !isMusicCategoryReadOnly"
                  type="button"
                  class="stage-btn px-2.5 hover:bg-red-400/15 hover:text-red-300"
                  :title="$t('settings.sound.bgm.categoryDelete')"
                  :aria-label="$t('settings.sound.bgm.categoryDelete')"
                  @click="handleDeleteMusicCategory"
                >
                  <FolderMinus :size="15" />
                </button>
                <button
                  type="button"
                  class="stage-btn px-2.5"
                  :title="$t('settings.sound.bgm.refresh')"
                  :aria-label="$t('settings.sound.bgm.refresh')"
                  @click="handleRefreshMusic"
                >
                  <RefreshCw :size="15" />
                </button>
              </div>
            </div>

            <!-- 音乐列表 -->
            <div>
              <p
                v-if="filteredMusicList.length === 0"
                class="py-8 text-center text-sm text-(--muted)"
              >
                {{ $t("settings.sound.bgm.empty") }}
              </p>
              <div v-else class="custom-scrollbar max-h-72 space-y-0.5 overflow-y-auto p-1.5">
                <div
                  v-for="music in filteredMusicList"
                  :key="music.url"
                  class="group flex cursor-pointer items-center gap-2 rounded-lg px-3 py-2 transition-colors"
                  :class="
                    uiStore.currentBackgroundMusic === music.url
                      ? 'bg-(--stage-accent)/15 text-(--stage-accent)'
                      : 'hover:bg-white/8'
                  "
                  :title="music.description || undefined"
                  @click="playMusic(music)"
                >
                  <button
                    type="button"
                    class="shrink-0 rounded p-0.5 transition-opacity"
                    :class="isMusicFavored(music.url) ? '' : 'opacity-0 group-hover:opacity-100'"
                    :title="
                      isMusicFavored(music.url)
                        ? $t('settings.sound.bgm.unfav')
                        : $t('settings.sound.bgm.fav')
                    "
                    @click.stop="handleToggleMusicFavorite(music.url)"
                  >
                    <Star
                      :size="14"
                      :class="
                        isMusicFavored(music.url)
                          ? 'fill-(--earned) text-(--earned)'
                          : 'text-(--muted) hover:text-(--ink)'
                      "
                    />
                  </button>
                  <span class="min-w-0 flex-1 truncate text-sm">{{
                    music.alias || music.name
                  }}</span>
                  <PluginTag
                    v-if="music.source && music.source !== 'game'"
                    :source="music.source"
                  />
                  <button
                    type="button"
                    class="stage-icon-btn size-7 opacity-0 group-hover:opacity-100"
                    :title="$t('settings.sound.meta.edit')"
                    @click.stop="openMeta(music, 'music')"
                  >
                    <SlidersHorizontal :size="14" />
                  </button>
                  <button
                    v-if="!music.source || music.source === 'game'"
                    type="button"
                    class="stage-icon-btn size-7 opacity-0 group-hover:opacity-100 hover:bg-red-400/15 hover:text-red-300"
                    :title="$t('settings.sound.common.delete')"
                    @click.stop="deleteMusic(music)"
                  >
                    <Trash2 :size="14" />
                  </button>
                </div>
              </div>
            </div>

            <!-- 上传 -->
            <div class="flex flex-wrap items-center gap-2 px-4 py-3 md:px-5">
              <button
                type="button"
                class="stage-btn"
                :disabled="isMusicCategoryReadOnly"
                @click="triggerFileUpload"
              >
                <UploadCloud :size="15" /> {{ $t("settings.sound.bgm.add") }}
              </button>
              <button type="button" class="stage-btn" @click="handleOpenMusicFolder">
                <FolderOpen :size="15" /> {{ $t("settings.sound.bgm.openFolder") }}
              </button>
              <span class="ms-auto truncate text-xs text-(--muted)">
                {{
                  selectedPaths.length > 0
                    ? $t("settings.sound.common.selectedCount", { count: selectedPaths.length })
                    : $t("settings.sound.common.noSelection")
                }}
              </span>
              <button
                type="button"
                class="stage-btn-primary"
                :disabled="selectedPaths.length === 0 || isMusicCategoryReadOnly"
                @click="uploadMusic"
              >
                {{ $t("settings.sound.common.confirmUpload") }}
              </button>
            </div>
          </div>
        </section>

        <section>
          <h3 class="stage-caption">{{ $t("settings.sound.ambient.title") }}</h3>
          <div class="stage-list">
            <!-- 文件库 -->
            <div>
              <div class="flex items-center justify-between px-4 pt-3 pb-1 text-xs md:px-5">
                <span class="text-(--muted)">{{ $t("settings.sound.ambient.importedFiles") }}</span>
                <span class="text-(--muted)">{{
                  $t("settings.sound.ambient.fileCount", { count: ambientFileList.length })
                }}</span>
              </div>
              <p
                v-if="ambientFileList.length === 0"
                class="py-6 text-center text-sm text-(--muted)"
              >
                {{ $t("settings.sound.ambient.empty") }}
              </p>
              <div v-else class="custom-scrollbar max-h-52 space-y-0.5 overflow-y-auto p-1.5">
                <div
                  v-for="ambient in ambientFileList"
                  :key="ambient.url"
                  class="group flex items-center gap-2 rounded-lg px-3 py-2 transition-colors hover:bg-white/8"
                >
                  <Wind :size="14" class="shrink-0 text-(--muted)" />
                  <span
                    class="min-w-0 flex-1 truncate text-sm"
                    :title="ambient.description || undefined"
                    >{{ ambient.alias || ambient.name }}</span
                  >
                  <PluginTag
                    v-if="ambient.source && ambient.source !== 'game'"
                    :source="ambient.source"
                  />
                  <button
                    type="button"
                    class="stage-icon-btn size-7 opacity-0 group-hover:opacity-100"
                    :title="$t('settings.sound.meta.edit')"
                    @click="openMeta(ambient, 'ambient')"
                  >
                    <SlidersHorizontal :size="14" />
                  </button>
                  <button
                    v-if="!ambient.source || ambient.source === 'game'"
                    type="button"
                    class="stage-icon-btn size-7 opacity-0 group-hover:opacity-100 hover:bg-red-400/15 hover:text-red-300"
                    :title="$t('settings.sound.common.delete')"
                    @click.stop="removeAmbientFile(ambient)"
                  >
                    <Trash2 :size="14" />
                  </button>
                  <button
                    type="button"
                    class="stage-btn px-2.5 py-1 text-xs"
                    :title="$t('settings.sound.ambient.addToTrack')"
                    @click="addFileToTrack(ambient)"
                  >
                    <Play :size="12" /> {{ $t("settings.sound.ambient.play") }}
                  </button>
                </div>
              </div>
            </div>

            <!-- 上传 -->
            <div class="flex flex-wrap items-center gap-2 px-4 py-3 md:px-5">
              <button type="button" class="stage-btn" @click="triggerAmbientUpload">
                <UploadCloud :size="15" /> {{ $t("settings.sound.ambient.add") }}
              </button>
              <span class="ms-auto truncate text-xs text-(--muted)">
                {{
                  selectedAmbientPaths.length > 0
                    ? $t("settings.sound.common.selectedCount", {
                        count: selectedAmbientPaths.length,
                      })
                    : $t("settings.sound.common.noSelection")
                }}
              </span>
              <button
                type="button"
                class="stage-btn-primary"
                :disabled="selectedAmbientPaths.length === 0"
                @click="uploadAmbientFiles"
              >
                {{ $t("settings.sound.common.confirmUpload") }}
              </button>
            </div>

            <!-- 活跃轨道（带单轨音量） -->
            <div>
              <div class="flex items-center justify-between px-4 pt-3 pb-1 text-xs md:px-5">
                <span class="text-(--muted)">{{ $t("settings.sound.ambient.playing") }}</span>
                <span class="text-(--muted)"
                  >{{ uiStore.ambientTracks.length }}/{{ maxAmbientTracks }}</span
                >
              </div>
              <p
                v-if="uiStore.ambientTracks.length === 0"
                class="px-4 py-6 text-center text-sm text-(--muted)"
              >
                {{ $t("settings.sound.ambient.noPlaying") }}
              </p>
              <div v-else class="custom-scrollbar max-h-64 space-y-1 overflow-y-auto p-1.5">
                <div
                  v-for="track in uiStore.ambientTracks"
                  :key="track.id"
                  class="group space-y-1 rounded-lg bg-(--stage-accent)/8 px-3 py-2"
                >
                  <div class="flex items-center gap-2">
                    <CloudRain :size="14" class="shrink-0 text-(--stage-accent)" />
                    <span class="min-w-0 flex-1 truncate text-sm">{{
                      getTrackDisplayName(track)
                    }}</span>
                    <button
                      type="button"
                      class="stage-icon-btn size-7"
                      :title="
                        track.paused
                          ? $t('settings.sound.ambient.resume')
                          : $t('settings.sound.ambient.pause')
                      "
                      @click="uiStore.toggleAmbientTrackPause(track.id)"
                    >
                      <Play v-if="track.paused" :size="13" />
                      <Pause v-else :size="13" />
                    </button>
                    <button
                      type="button"
                      class="stage-icon-btn size-7 hover:bg-red-400/15 hover:text-red-300"
                      :title="$t('settings.sound.ambient.removeTrack')"
                      @click="uiStore.removeAmbientTrack(track.id)"
                    >
                      <X :size="13" />
                    </button>
                  </div>
                  <div class="flex items-center gap-2 ps-6">
                    <span class="w-8 shrink-0 text-xs text-(--muted)">{{
                      $t("settings.sound.ambient.volumeLabel")
                    }}</span>
                    <Slider
                      :model-value="track.volume"
                      class="flex-1"
                      @change="(val: number) => uiStore.updateAmbientTrackVolume(track.id, val)"
                    />
                    <span class="w-8 shrink-0 text-right text-xs text-(--muted)">{{
                      track.volume
                    }}</span>
                  </div>
                </div>
              </div>
              <div class="px-4 pt-1 pb-3 md:px-5">
                <button
                  type="button"
                  class="stage-btn w-full"
                  :disabled="uiStore.ambientTracks.length === 0"
                  @click="stopAllAmbient"
                >
                  <Square :size="13" /> {{ $t("settings.sound.ambient.stopAll") }}
                </button>
              </div>
            </div>
          </div>
        </section>
      </div>

      <!-- 智能音乐 -->
      <SmartMusicPanel v-else :tab="smartTab" />
    </GlassSplit>

    <AudioMetaModal
      :item="metaItem"
      :kind="metaKind"
      @close="metaItem = null"
      @saved="onMetaSaved"
    />

    <!-- 音频播放器 (隐藏) -->
    <audio ref="characterTestPlayer"></audio>
    <audio ref="bubbleTestPlayer"></audio>
    <audio ref="achievementTestPlayer"></audio>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Slider, Toggle } from "../../base";
import GlassRow from "@/components/ui/GlassRow.vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import PluginTag from "@/components/ui/PluginTag.vue";
import AudioMetaModal from "../sound/AudioMetaModal.vue";
import SmartMusicPanel, { type SmartMusicTab } from "../sound/SmartMusicPanel.vue";
import { loadSmartMusicConfig, smartMusicConfig } from "@/composables/useSmartMusic";
import { musicDialogFilters } from "@/utils/dialogFilters";
import { unlockAchievement } from "@/api/services/achievement";
import {
  musicDelete,
  musicGetAll,
  musicUpload,
  musicListCategories,
  musicCreateCategory,
  musicDeleteCategory,
  openMusicFolder,
  setCurrentBackgroundMusic,
} from "../../../api/services/music";
import {
  ambientGetAll,
  ambientUpload,
  ambientDelete,
  type AmbientItem,
} from "../../../api/services/ambient";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { useDialogStore } from "../../../stores/modules/ui/dialog";
import { useRoleArchiveStore } from "../../../stores/modules/ui/role-archive";
import { useSettingsStore } from "../../../stores/modules/settings";
import {
  currentDeviceId,
  devices as outputDevices,
  labelsAvailable,
  permissionDenied,
  refreshDevices,
  requestDeviceLabels,
  setDevice,
  supported as audioOutputSupported,
} from "../../../utils/audioOutputManager";
import { decodePathFileName } from "../../../utils/path";
import {
  ChevronLeft,
  CloudRain,
  FolderMinus,
  FolderOpen,
  FolderPlus,
  Library,
  MessageCircle,
  MicVocal,
  Music,
  Pause,
  Play,
  RefreshCw,
  Repeat,
  Repeat1,
  ScanLine,
  Shuffle,
  SlidersHorizontal,
  Speaker,
  Square,
  Star,
  Trash2,
  Trophy,
  UploadCloud,
  Volume2,
  Wand2,
  Wind,
  X,
} from "@lucide/vue";

const uiStore = useUIStore();
const settingsStore = useSettingsStore();
const dialogStore = useDialogStore();
const roleStore = useRoleArchiveStore();
const { t } = useI18n();

const SECTIONS = [
  { key: "basic", icon: Speaker },
  { key: "library", icon: Library },
] as const;
const SMART_TABS: { key: SmartMusicTab; label: string }[] = [
  { key: "time", label: "settings.sound.smart.timeSlots" },
  { key: "agent", label: "settings.sound.smart.agent" },
  { key: "weather", label: "settings.sound.smart.weather" },
  { key: "particle", label: "settings.sound.smart.particle" },
  { key: "scene", label: "settings.sound.smart.scene" },
];
type SectionKey = (typeof SECTIONS)[number]["key"] | "smart";
const section = ref<SectionKey>("basic");
const smartTab = ref<SmartMusicTab>("time");
/** 窄屏下目录与正文分屏显示 */
const narrowView = ref<"menu" | "main">("menu");

function openSection(key: SectionKey) {
  section.value = key;
  narrowView.value = "main";
}
function openSmartTab(key: SmartMusicTab) {
  smartTab.value = key;
  openSection("smart");
}

const paneTitle = computed(() =>
  section.value === "smart"
    ? t(SMART_TABS.find((tab) => tab.key === smartTab.value)!.label)
    : t(`settings.sound.sections.${section.value}.title`),
);

// 状态绑定
const characterVolume = computed({
  get: () => settingsStore.characterVolume,
  set: (val: number) => settingsStore.update("audio.characterVolume", val),
});
const bubbleVolume = computed({
  get: () => settingsStore.bubbleVolume,
  set: (val: number) => settingsStore.update("audio.bubbleVolume", val),
});
const backgroundVolume = computed({
  get: () => settingsStore.backgroundVolume,
  set: (val: number) => settingsStore.update("audio.backgroundVolume", val),
});
const achievementVolume = computed({
  get: () => settingsStore.achievementVolume,
  set: (val: number) => settingsStore.update("audio.achievementVolume", val),
});
// 环境音音量双向绑定
const ambientVolume = computed({
  get: () => settingsStore.ambientVolume,
  set: (val: number) => settingsStore.update("audio.ambientVolume", val),
});

// ========== 输出音频设备（设置顶部） ==========
const currentDeviceLabel = computed(() => {
  if (!currentDeviceId.value) return t("settings.sound.device.usingSystemDefault");
  const found = outputDevices.value.find((d) => d.deviceId === currentDeviceId.value);
  return found
    ? t("settings.sound.device.currentOutput", { label: found.label })
    : t("settings.sound.device.unavailableFallback");
});

const onOutputDeviceChange = async (e: Event) => {
  const target = e.target as HTMLSelectElement;
  await setDevice(target.value);
};

const requestDeviceLabelsAndRefresh = async () => {
  await requestDeviceLabels(true);
  await refreshDevices(false);
};

// 音频引用
const characterTestPlayer = ref<HTMLAudioElement | null>(null);
const bubbleTestPlayer = ref<HTMLAudioElement | null>(null);
const achievementTestPlayer = ref<HTMLAudioElement | null>(null);
const backgroundAudioPlayer = ref<HTMLAudioElement | null>(null);

interface MusicItem {
  name: string;
  url: string;
  category?: string;
  source?: string;
  plugin_id?: string | null;
  alias?: string;
  volume?: number;
  description?: string;
}

void loadSmartMusicConfig();

// 音乐 / 环境音设定弹窗
const metaItem = ref<MusicItem | AmbientItem | null>(null);
const metaKind = ref<"music" | "ambient">("music");
function openMeta(item: MusicItem | AmbientItem, kind: "music" | "ambient") {
  metaKind.value = kind;
  metaItem.value = item;
}
async function onMetaSaved() {
  if (metaKind.value === "music") await loadMusicList();
  else await loadAmbientList();
}

const musicList = ref<MusicItem[]>([]);

// 音乐分类（子文件夹 = 子分类）
const musicCategories = ref<string[]>([]);
const currentMusicCategory = ref<string>("全部");
const newMusicCategoryName = ref("");
const VIRTUAL_CATEGORY = "插件";
const isMusicCategoryReadOnly = computed(() => currentMusicCategory.value === VIRTUAL_CATEGORY);

// 音乐收藏（localStorage 置顶）
const MUSIC_FAVORED_KEY = "lingchat.music.favored.v1";
const musicFavored = ref<string[]>([]);
const isMusicFavored = (url: string): boolean => musicFavored.value.includes(url);
function handleToggleMusicFavorite(url: string): void {
  if (musicFavored.value.includes(url)) {
    musicFavored.value = musicFavored.value.filter((u) => u !== url);
  } else {
    musicFavored.value.push(url);
  }
  localStorage.setItem(MUSIC_FAVORED_KEY, JSON.stringify(musicFavored.value));
}

// 根据分类过滤音乐列表，并按收藏置顶排序
const filteredMusicList = computed(() => {
  const base =
    !currentMusicCategory.value || currentMusicCategory.value === "全部"
      ? musicList.value
      : musicList.value.filter((m) => m.category === currentMusicCategory.value);
  const favored = [...base].filter((m) => isMusicFavored(m.url));
  const unfavored = [...base].filter((m) => !isMusicFavored(m.url));
  return [...favored, ...unfavored];
});

// 批量上传状态
const selectedPaths = ref<string[]>([]);

// 播放模式设定 (loop-list: 列表循环, loop-single: 单曲循环, random: 随机)
type PlaybackMode = "loop-list" | "loop-single" | "random";
const modeText = computed(() => ({
  "loop-list": t("settings.sound.bgm.mode.loopList"),
  "loop-single": t("settings.sound.bgm.mode.loopSingle"),
  random: t("settings.sound.bgm.mode.random"),
}));

// 播放模式切换逻辑
const togglePlaybackMode = () => {
  const modes: PlaybackMode[] = ["loop-list", "loop-single", "random"];
  const currentIndex = modes.indexOf(uiStore.bgMusicMode);
  const choice = modes[(currentIndex + 1) % modes.length];
  if (choice) uiStore.bgMusicMode = choice;
  else uiStore.bgMusicMode = "loop-list";
};

const inferMusicNameFromUrl = (musicUrl: string): string => {
  if (!musicUrl || musicUrl === "None") return t("settings.sound.bgm.noMusicSelected");
  const fileName = decodeURIComponent(musicUrl.split("/").pop() || "");
  if (!fileName) return t("settings.sound.bgm.noMusicSelected");
  return fileName.replace(/\.[^/.]+$/, "") || fileName;
};

// 当前音乐名：computed 依赖 uiStore.currentBackgroundMusic / musicList / locale，
// 切歌、删歌或切换语言时会自动重新求值（无需手动同步）
const currentMusicName = computed(() => {
  const currentUrl = uiStore.currentBackgroundMusic;
  if (!currentUrl || currentUrl === "None") return t("settings.sound.bgm.noMusicSelected");
  const matched = musicList.value.find((item) => item.url === currentUrl);
  return matched?.alias || matched?.name || inferMusicNameFromUrl(currentUrl);
});

// 音量更新逻辑
const updateCharacterVolume = (value: number) => {
  settingsStore.update("audio.characterVolume", value);
  if (characterTestPlayer.value) characterTestPlayer.value.volume = value / 100;
};

const updateBubbleVolume = (value: number) => {
  settingsStore.update("audio.bubbleVolume", value);
  if (bubbleTestPlayer.value) bubbleTestPlayer.value.volume = value / 100;
};

const updateBackgroundVolume = (value: number) => {
  settingsStore.update("audio.backgroundVolume", value);
  if (backgroundAudioPlayer.value) backgroundAudioPlayer.value.volume = value / 100;
};

const updateAchievementVolume = (value: number) => {
  settingsStore.update("audio.achievementVolume", value);
  if (achievementTestPlayer.value) achievementTestPlayer.value.volume = value / 100;
};
// 更新环境音音量（全局控制所有环境音轨道）
const updateAmbientVolume = (value: number) => {
  settingsStore.update("audio.ambientVolume", value);
};

// ========== 环境音管理 ==========
const maxAmbientTracks = 8;

// 环境音文件库条目（服务端存储）
const ambientFileList = ref<AmbientItem[]>([]);
const selectedAmbientPaths = ref<string[]>([]);

// 从文件URL推断显示名称
const inferTrackName = (src: string): string => {
  if (!src) return t("settings.sound.ambient.unknownName");
  try {
    // convertFileSrc 生成的 URL 取最后一段
    const parts = src.split(/[/\\]/);
    const name = parts[parts.length - 1] || t("settings.sound.ambient.unknownName");
    return (
      decodeURIComponent(name.replace(/\.[^/.]+$/, "")) || t("settings.sound.ambient.unknownName")
    );
  } catch {
    return t("settings.sound.ambient.unknownName");
  }
};

// 停止单条环境音轨道
const stopAmbientTrack = (id: string) => {
  uiStore.removeAmbientTrack(id);
};

// 停止所有环境音
const stopAllAmbient = () => {
  uiStore.clearAmbientTracks();
};

// 触发环境音文件选择
// 打开系统文件对话框选择环境音（拿路径，避免读文件进内存）
const triggerAmbientUpload = async () => {
  const selected = await openDialog({
    multiple: true,
    filters: musicDialogFilters(),
  });
  if (!selected) return;
  selectedAmbientPaths.value = extractDialogPaths(selected);
};

/**
 * 从 openDialog 的返回中提取文件路径列表。
 *
 * 桌面端返回：string（单选）或 string[]（多选）
 * Android 返回：{ files: string[] }（SAF content:// URI）
 * 兼容两种格式，过滤空值。
 */
const extractDialogPaths = (selected: unknown): string[] => {
  const raw = Array.isArray(selected)
    ? selected
    : selected && typeof selected === "object" && "files" in (selected as any)
      ? (selected as any).files
      : [selected];
  return raw
    .map((p: any) => (typeof p === "string" ? p : p?.path))
    .filter((p: any) => typeof p === "string" && p.length > 0);
};

// 从服务端加载环境音列表
const loadAmbientList = async () => {
  try {
    ambientFileList.value = await ambientGetAll();
  } catch (e) {
    console.error("加载环境音列表失败:", e);
  }
};

// 确认上传已选环境音文件到服务端
const uploadAmbientFiles = async () => {
  if (selectedAmbientPaths.value.length === 0) {
    await dialogStore.alert(t("settings.sound.ambient.selectFilesFirst"));
    return;
  }
  const allowedExts = [".mp3", ".wav", ".flac", ".ogg"];
  try {
    // 串行上传（仅传源文件路径，Rust 侧复制）
    for (const path of selectedAmbientPaths.value) {
      // content:// URI 文件名是 URL 编码的，解码后才是真实文件名
      const fileName = decodePathFileName(path);
      const fileExt = fileName.slice(fileName.lastIndexOf(".")).toLowerCase();
      if (!allowedExts.includes(fileExt))
        throw new Error(t("settings.sound.common.unsupportedFormat", { name: fileName }));
      await ambientUpload(path, fileName);
    }
    selectedAmbientPaths.value = [];
    await loadAmbientList();
  } catch (error: any) {
    console.error("上传环境音失败:", error);
    const rawMsg = error.message || String(error);
    const translated =
      rawMsg === "MUSIC_INVALID_FORMAT" ? t("ui.musicImport.errors.MUSIC_INVALID_FORMAT") : rawMsg;
    await dialogStore.alert(translated || t("settings.sound.ambient.uploadFailed"));
  }
};

// 从文件库添加到播放轨道
const addFileToTrack = (ambient: AmbientItem) => {
  uiStore.addAmbientTrack({
    src: ambient.url,
    name: ambient.alias || ambient.name,
    volume: 80,
    loop: true,
    fade: true,
  });
  unlockAchievement("first_ambient").catch(console.error);
};

// 从服务端删除环境音文件
const removeAmbientFile = async (ambient: AmbientItem) => {
  if (
    !(await dialogStore.confirm(t("settings.sound.ambient.confirmDelete", { name: ambient.name })))
  )
    return;
  try {
    await ambientDelete(ambient.url);
    // 同时移除使用该文件的活跃轨道
    const tracksToRemove = uiStore.ambientTracks.filter((tr) => tr.src === ambient.url);
    for (const track of tracksToRemove) {
      uiStore.removeAmbientTrack(track.id);
    }
    await loadAmbientList();
  } catch (error: any) {
    console.error("删除环境音失败:", error);
    await dialogStore.alert(t("settings.sound.ambient.deleteFailed"));
  }
};

// 获取轨道显示名称（优先使用 name 字段，回退到路径推断）
const getTrackDisplayName = (track: { name?: string; src: string }): string => {
  if (track.name) return track.name;
  return inferTrackName(track.src);
};

watch(
  () => settingsStore.backgroundVolume,
  (newVolume) => {
    if (backgroundAudioPlayer.value) backgroundAudioPlayer.value.volume = newVolume / 100;
  },
);

// currentMusicName 已改为 computed，自动依赖 uiStore.currentBackgroundMusic，无需手动 watch 同步

// 监听播放器状态控制本地播放器
watch(
  () => uiStore.bgMusicPaused,
  (isPaused) => {
    if (!backgroundAudioPlayer.value || !backgroundAudioPlayer.value.src) return;
    if (isPaused) {
      backgroundAudioPlayer.value.pause();
    } else {
      backgroundAudioPlayer.value.play().catch((e) => console.error("播放失败:", e));
    }
  },
);

const playCharacterTestSound = () => {
  if (!characterTestPlayer.value) return;
  characterTestPlayer.value.src = "/audio_effects/角色音量测试.wav";
  characterTestPlayer.value.play().catch((e) => console.error("测试角色音量播放失败:", e));
};

const playBubbleTestSound = () => {
  if (!bubbleTestPlayer.value) return;
  bubbleTestPlayer.value.src = "/audio_effects/疑问.wav";
  bubbleTestPlayer.value.play().catch((e) => console.error("测试气泡音量播放失败:", e));
};

const playAchievementTestSound = () => {
  if (!achievementTestPlayer.value) return;
  achievementTestPlayer.value.src = "/audio_effects/achievement_common.wav";
  achievementTestPlayer.value.play().catch((e) => console.error("测试成就音量播放失败:", e));
};

const loadMusicList = async () => {
  musicList.value = await musicGetAll();
};

// 加载音乐分类列表
const loadMusicCategories = async () => {
  const cats = await musicListCategories();
  musicCategories.value = cats;
  if (currentMusicCategory.value !== "全部" && !cats.includes(currentMusicCategory.value)) {
    currentMusicCategory.value = "全部";
  }
};

// 新建音乐分类
const handleCreateMusicCategory = async () => {
  const name = newMusicCategoryName.value.trim();
  if (!name) return;
  try {
    await musicCreateCategory(name);
    newMusicCategoryName.value = "";
    await loadMusicCategories();
    await loadMusicList();
  } catch (error: any) {
    dialogStore.alert(typeof error === "string" ? error : error.message || "创建分类失败");
  }
};

// 删除当前选中的音乐分类（音乐移到根目录）
const handleDeleteMusicCategory = async () => {
  const cat = currentMusicCategory.value;
  if (cat === "全部" || cat === VIRTUAL_CATEGORY) return;
  if (
    !(await dialogStore.confirm(t("settings.sound.bgm.categoryDeleteConfirmMove", { name: cat })))
  )
    return;
  try {
    await musicDeleteCategory(cat, "move");
    currentMusicCategory.value = "全部";
    await loadMusicCategories();
    await loadMusicList();
  } catch (error: any) {
    dialogStore.alert(typeof error === "string" ? error : error.message || "删除分类失败");
  }
};

// 刷新音乐与分类
const handleRefreshMusic = async () => {
  await loadMusicCategories();
  await loadMusicList();
};

// 打开音乐所在文件夹
const handleOpenMusicFolder = async () => {
  try {
    await openMusicFolder();
  } catch (error: any) {
    dialogStore.alert(typeof error === "string" ? error : error.message || "打开文件夹失败");
  }
};

const deleteMusic = async (music: MusicItem) => {
  if (!music) return;
  if (!(await dialogStore.confirm(t("settings.sound.bgm.confirmDelete", { name: music.name }))))
    return;

  try {
    await musicDelete(music.url);
    const deletedMusicUrl = music.url;

    if (uiStore.currentBackgroundMusic === deletedMusicUrl) {
      uiStore.currentBackgroundMusic = "None";
      await setCurrentBackgroundMusic("None");

      if (backgroundAudioPlayer.value) {
        backgroundAudioPlayer.value.pause();
        backgroundAudioPlayer.value.currentTime = 0;
        backgroundAudioPlayer.value.src = "";
      }
      uiStore.bgMusicPaused = true;
    }
    await loadMusicList();
  } catch (error) {
    console.error("删除音乐失败:", error);
    await dialogStore.alert(t("settings.sound.bgm.deleteFailed"));
  }
};

// 批量上传逻辑
const uploadMusic = async () => {
  if (isMusicCategoryReadOnly.value) return;
  if (selectedPaths.value.length === 0) {
    await dialogStore.alert(t("settings.sound.bgm.selectFilesFirst"));
    return;
  }

  try {
    // 串行上传（仅传源文件路径，Rust 侧复制 + magic 校验）
    for (const path of selectedPaths.value) {
      // content:// URI 文件名是 URL 编码的，解码后才是真实文件名
      const fileName = decodePathFileName(path);
      const upCat = currentMusicCategory.value === "全部" ? undefined : currentMusicCategory.value;
      const result = await musicUpload(path, fileName, upCat);
      // 自动修正时弹顶部 amber notice
      if (result.was_corrected) {
        const originalExt = result.original_name.split(".").pop() || "";
        roleStore.showCorrected({
          title: t("ui.notice.autoCorrected.title"),
          message: t("ui.notice.autoCorrected.music", {
            original: result.original_name,
            originalExt,
            detected: result.detected_kind,
            corrected: result.actual_name,
          }),
        });
      }
    }

    selectedPaths.value = [];
    await loadMusicList();
    await loadMusicCategories();
  } catch (error: any) {
    console.error("批量上传音乐出现问题:", error);
    const rawMsg = error.message || String(error);
    const translated =
      rawMsg === "MUSIC_INVALID_FORMAT" ? t("ui.musicImport.errors.MUSIC_INVALID_FORMAT") : rawMsg;
    await dialogStore.alert(translated || t("settings.sound.bgm.uploadFailed"));
  }
};

const playPauseButtonText = computed(() =>
  !uiStore.bgMusicPaused ? t("settings.sound.bgm.pause") : t("settings.sound.bgm.play"),
);

const playMusic = async (music: MusicItem) => {
  let musicUrl = music.url;
  unlockAchievement("first_bgm").catch(console.error);

  // 单曲循环的逻辑要更特殊一点
  // if (uiStore.bgMusicMode === 'loop-single') {
  //   musicUrl = uiStore.currentBackgroundMusic
  // }

  if (uiStore.currentBackgroundMusic === musicUrl) {
    uiStore.bgMusicPaused = false;
  }

  uiStore.currentBackgroundMusic = musicUrl;
  uiStore.bgMusicPaused = false;
  uiStore.bgMusicStoped = false;

  try {
    // await setCurrentBackgroundMusic(musicUrl)
  } catch (error) {
    console.error("保存背景音乐失败:", error);
  }
};

const handlePlayPause = () => {
  if (uiStore.currentBackgroundMusic === "None") return; // 未选曲目时不自动选中
  uiStore.bgMusicPaused = !uiStore.bgMusicPaused;
};

const handleStop = () => {
  uiStore.bgMusicStoped = true;
  uiStore.bgMusicPaused = true;
  uiStore.currentBackgroundMusic = "None";
  if (backgroundAudioPlayer.value) {
    backgroundAudioPlayer.value.currentTime = 0;
  }
};

// 打开系统文件对话框选择音乐（仅拿路径）
const triggerFileUpload = async () => {
  if (isMusicCategoryReadOnly.value) return;
  const selected = await openDialog({
    multiple: true,
    filters: musicDialogFilters(),
  });
  if (!selected) return;
  selectedPaths.value = extractDialogPaths(selected);
};

onMounted(async () => {
  // 加载音乐收藏
  try {
    const raw = localStorage.getItem(MUSIC_FAVORED_KEY);
    musicFavored.value = raw ? JSON.parse(raw) : [];
  } catch {
    musicFavored.value = [];
  }
  await loadMusicList();
  await loadMusicCategories();
  await loadAmbientList();

  // 初始化音量
  if (characterTestPlayer.value) characterTestPlayer.value.volume = characterVolume.value / 100;
  if (bubbleTestPlayer.value) bubbleTestPlayer.value.volume = bubbleVolume.value / 100;
  if (achievementTestPlayer.value)
    achievementTestPlayer.value.volume = achievementVolume.value / 100;

  if (backgroundAudioPlayer.value) {
    backgroundAudioPlayer.value.volume = backgroundVolume.value / 100;
    if (uiStore.currentBackgroundMusic && uiStore.currentBackgroundMusic !== "None") {
      backgroundAudioPlayer.value.src = uiStore.currentBackgroundMusic;
      // 如果 Store 中的状态是播放，则尝试恢复播放
      if (!uiStore.bgMusicPaused) {
        backgroundAudioPlayer.value.play().catch((e) => console.warn("自动播放受限:", e));
      }
    }
  }
});
</script>

<style>
/* 仅保留无法用简短 Tailwind 涵盖的自定义滚动条样式 */
.custom-scrollbar::-webkit-scrollbar {
  width: 6px;
}
.custom-scrollbar::-webkit-scrollbar-track {
  background: transparent;
}
.custom-scrollbar::-webkit-scrollbar-thumb {
  background-color: rgba(255, 255, 255, 0.2);
  border-radius: 20px;
}
.custom-scrollbar::-webkit-scrollbar-thumb:hover {
  background-color: rgba(255, 255, 255, 0.4);
}
</style>
