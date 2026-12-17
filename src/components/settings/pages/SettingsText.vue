<template>
  <div class="glass-stage flex h-full justify-center text-(--ink)">
    <GlassSplit
      class="max-w-[1240px]"
      :pane="uiStore.isNarrowScreen ? (narrowView === 'menu' ? 'index' : 'main') : undefined"
      :title="$t(`settings.text.sections.${section}.title`)"
      :subtitle="$t(`settings.text.sections.${section}.desc`)"
    >
      <template #index>
        <h2 class="flex items-center gap-3 text-lg font-bold md:text-2xl">
          <SlidersHorizontal
            :size="22"
            :stroke-width="1.7"
            class="shrink-0 text-(--stage-accent)"
          />
          {{ $t("nav.text") }}
        </h2>

        <nav
          class="mt-5 flex flex-col gap-0.5 border-t border-(--rule) pt-3"
          :aria-label="$t('nav.text')"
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
            <span class="truncate">{{ $t(`settings.text.sections.${item.key}.title`) }}</span>
          </button>
        </nav>

        <div class="mt-auto grid gap-2 pt-8">
          <button
            v-if="!isFreeDialogMode"
            type="button"
            class="stage-btn w-full justify-start border-red-300/40 text-red-200 hover:bg-red-400/15 hover:text-red-100"
            @click="handleExitScript"
          >
            <LogOut :size="16" class="shrink-0" />
            {{ $t("settings.text.back.exitScript") }}
          </button>
          <button
            type="button"
            class="stage-btn w-full justify-start"
            :title="$t('settings.text.docs.desc')"
            @click="openWebsite(DOCS_URL)"
          >
            <BookOpen :size="16" class="shrink-0" />
            {{ $t("settings.text.docs.button") }}
          </button>
          <button type="button" class="stage-btn w-full justify-start" @click="returnToMain">
            <House :size="16" class="shrink-0" />
            {{ $t("settings.text.back.button") }}
          </button>
        </div>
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

      <!-- 文本与对话 -->
      <div v-if="section === 'dialogue'" class="space-y-7">
        <section>
          <h3 class="stage-caption">{{ $t("settings.text.groups.display") }}</h3>
          <div class="stage-list">
            <GlassRow :title="$t('settings.text.zoom.title')" :desc="$t('settings.text.zoom.desc')">
              <div class="flex items-center gap-3">
                <span class="text-sm text-(--muted) tabular-nums">
                  {{ Math.round(currentZoom * 100) }}%
                </span>
                <div class="stage-segment">
                  <button
                    v-for="preset in ZOOM_PRESETS"
                    :key="preset.key"
                    type="button"
                    :aria-pressed="currentZoom === preset.value"
                    @click="setUiZoom(preset.value)"
                  >
                    {{ $t(`settings.text.zoom.${preset.key}`) }}
                  </button>
                </div>
              </div>
            </GlassRow>
            <GlassRow :title="$t('settings.text.font.title')" stack>
              <div class="flex flex-wrap items-stretch gap-2">
                <select
                  v-model="fontFamily"
                  class="stage-field w-auto max-w-56 min-w-36 flex-none cursor-pointer py-2"
                  :title="$t('settings.text.font.selectHint')"
                  @focus="ensureSystemFonts"
                  @pointerdown="ensureSystemFonts"
                >
                  <option value="">{{ $t("settings.text.font.default") }}</option>
                  <optgroup
                    v-if="importedFonts.length > 0"
                    :label="$t('settings.text.font.imported')"
                  >
                    <option v-for="f in importedFonts" :key="f.name" :value="f.name">
                      {{ f.name }}
                    </option>
                  </optgroup>
                  <option v-if="importedFonts.length > 0" disabled>──────────</option>
                  <option v-if="fontsLoading" value="" disabled>
                    {{ $t("settings.text.font.loading") }}
                  </option>
                  <option v-for="f in systemFonts" :key="f" :value="f">{{ f }}</option>
                </select>
                <button
                  type="button"
                  class="stage-btn px-2.5"
                  :title="$t('settings.text.font.importTitle')"
                  :aria-label="$t('settings.text.font.importTitle')"
                  @click="handleImportFont"
                >
                  <Import :size="16" />
                </button>
                <div
                  class="min-w-40 flex-1 truncate rounded-lg border border-dashed border-(--rule) px-3 py-2 text-sm"
                  :style="{ fontFamily: demoFontFamily }"
                >
                  {{ $t("settings.text.font.demo") }}
                </div>
              </div>
            </GlassRow>
            <GlassRow :title="$t('settings.text.speed.title')" stack>
              <Slider v-model="textSpeed" @change="textSpeedChange">{{
                $t("settings.text.speed.label")
              }}</Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.text.autoAdvance.title')" stack>
              <Slider v-model="autoAdvanceDelay" :min="0" :max="2000" :step="100">
                <template #left>{{ autoAdvanceDelay }}</template>
                <template #right>ms</template>
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.text.sample.title')" stack>
              <div class="rounded-lg bg-black/20 px-4 py-3 text-sm">
                <Text :speed="textSpeedSample">{{ $t("settings.text.sample.demo") }}</Text>
              </div>
            </GlassRow>
          </div>
        </section>

        <!-- 剧本模式临时关闭台词合并，整个分组隐藏 -->
        <section v-if="!gameStore.runningScript">
          <h3 class="stage-caption">{{ $t("settings.text.groups.merge") }}</h3>
          <div class="stage-list">
            <!-- 同角色连续短句自动合并续打，0 为关闭 -->
            <GlassRow :title="$t('settings.text.mergeLine.title')" stack>
              <Slider v-model="mergeLineThreshold" :min="0" :max="100" :step="1">
                <template #left>{{ mergeLineThreshold }}</template>
                <template #right>{{ $t("settings.text.mergeLine.unit") }}</template>
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.text.mergeDelay.title')" stack>
              <Slider v-model="mergeLineDelay" :min="0" :max="1000" :step="50">
                <template #left>{{ mergeLineDelay }}</template>
                <template #right>ms</template>
              </Slider>
            </GlassRow>
            <GlassRow :title="$t('settings.text.mergeMotion.title')">
              <div class="stage-segment">
                <button
                  v-for="mode in MERGE_MOTION_MODES"
                  :key="mode"
                  type="button"
                  :aria-pressed="mergeMotionMode === mode"
                  @click="mergeMotionMode = mode"
                >
                  {{ $t(`settings.text.mergeMotion.${mode}`) }}
                </button>
              </div>
            </GlassRow>
          </div>
        </section>

        <!-- 剧本模式下回复台词数量不可调整，整个分组隐藏 -->
        <section v-if="!gameStore.runningScript">
          <h3 class="stage-caption">{{ $t("settings.text.groups.conversation") }}</h3>
          <div class="stage-list">
            <!-- 回复台词数量是随存档保存的运行时状态，进入对话后才能调整 -->
            <GlassRow
              :title="$t('settings.text.replyLength.title')"
              :desc="
                replyLengthMode === null
                  ? $t('settings.text.replyLength.unavailable')
                  : $t('settings.text.replyLength.desc')
              "
              stack
            >
              <div class="stage-segment">
                <button
                  v-for="opt in REPLY_LENGTH_OPTIONS"
                  :key="opt.value"
                  type="button"
                  :aria-pressed="replyLengthMode === opt.value"
                  :disabled="replyLengthMode === null || replyLengthSaving"
                  @click="setReplyLengthMode(opt.value)"
                >
                  {{ $t(opt.labelKey) }}
                </button>
              </div>
            </GlassRow>
          </div>
        </section>
      </div>

      <!-- 样式 -->
      <div v-else-if="section === 'style'" class="stage-list">
        <GlassRow
          :title="$t('settings.text.language.title')"
          :desc="$t('settings.text.language.desc')"
        >
          <select
            :value="locale"
            class="stage-field w-auto cursor-pointer py-2"
            @change="setLocale(($event.target as HTMLSelectElement).value as AppLocale)"
          >
            <option v-for="opt in SUPPORTED_LOCALES" :key="opt.value" :value="opt.value">
              {{ opt.label }}
            </option>
          </select>
        </GlassRow>
        <GlassRow
          :title="$t('settings.text.accent.title')"
          :desc="$t('settings.text.accent.desc')"
          stack
        >
          <div class="flex flex-wrap items-center gap-3">
            <button
              v-for="preset in ACCENT_PRESETS"
              :key="preset.id"
              type="button"
              class="size-8 rounded-full outline-2 outline-offset-3 outline-transparent transition hover:scale-110 aria-pressed:outline-white/80"
              :style="{ backgroundColor: preset.color }"
              :aria-pressed="accentColor === preset.color"
              :aria-label="$t(`settings.text.accent.presets.${preset.id}`)"
              :title="$t(`settings.text.accent.presets.${preset.id}`)"
              @click="accentColor = preset.color"
            />
            <label
              class="relative grid size-8 cursor-pointer place-items-center rounded-full outline-2 outline-offset-3 transition hover:scale-110"
              :class="
                isCustomAccent
                  ? 'outline-white/80'
                  : 'border border-dashed border-white/40 text-(--muted) outline-transparent'
              "
              :style="isCustomAccent ? { backgroundColor: accentColor } : undefined"
              :title="$t('settings.text.accent.custom')"
            >
              <Pipette v-if="!isCustomAccent" :size="15" />
              <input
                type="color"
                class="absolute inset-0 cursor-pointer opacity-0"
                :value="accentColor"
                :aria-label="$t('settings.text.accent.custom')"
                @input="accentColor = ($event.target as HTMLInputElement).value"
              />
            </label>
            <button
              v-if="accentColor !== DEFAULT_ACCENT"
              type="button"
              class="stage-btn ms-1"
              @click="accentColor = DEFAULT_ACCENT"
            >
              <RotateCcw :size="14" />
              {{ $t("settings.text.accent.reset") }}
            </button>
          </div>
        </GlassRow>
        <GlassRow
          :title="$t('ui.affection.colorModeLabel')"
          :desc="$t('ui.affection.appearanceGroup')"
        >
          <div class="stage-segment">
            <button
              v-for="mode in affectionColorModes"
              :key="mode"
              type="button"
              :aria-pressed="appearance.affectionColorMode === mode"
              @click="appearance.affectionColorMode = mode"
            >
              {{ $t(`ui.affection.colorModes.${mode}`, { mode: petColorModeLabel }) }}
            </button>
          </div>
        </GlassRow>
        <!-- 生成中输入框化为胶囊可预输入下一句；关闭则沿用输入与回复互斥切换。
             剧本模式强制旧版布局，开关禁用 -->
        <GlassRow
          :title="$t('settings.text.inputDock.title')"
          :desc="$t('settings.text.inputDock.desc')"
        >
          <Toggle
            :checked="settingsStore.text.inputDock"
            :disabled="!!gameStore.runningScript"
            @change="toggleInputDock"
          />
        </GlassRow>
        <!-- 轻量模式 demo：仅桌面端开发模式，用于验证隐藏到托盘后能回收多少内存 -->
        <GlassRow
          v-if="isDevMode && !isMobileDevice"
          title="轻量模式（Dev）"
          desc="卸载角色舞台后隐藏主窗口，点击托盘图标还原。"
        >
          <button type="button" class="stage-btn" @click="enterLiteMode">隐藏到托盘</button>
        </GlassRow>
      </div>

      <!-- 额外功能 -->
      <div v-else-if="section === 'extra'" class="space-y-7">
        <div class="stage-list">
          <GlassRow
            :title="$t('settings.text.sedentary.title')"
            :desc="$t('settings.text.sedentary.desc')"
          >
            <Toggle
              :checked="settingsStore.text.sedentaryReminder"
              @change="toggleSedentaryReminder"
            />
          </GlassRow>
        </div>

        <section>
          <h3 class="stage-caption">{{ $t("settings.text.groups.voice") }}</h3>
          <div class="stage-list">
            <GlassRow :title="$t('settings.text.ttsCache.title')" stack>
              <div class="space-y-1.5 text-sm">
                <div class="flex items-baseline justify-between gap-3">
                  <span class="text-(--muted)">{{ $t("settings.text.ttsCache.current") }}</span>
                  <span class="text-base font-semibold">{{ ttsCacheSize }}</span>
                </div>
                <p class="text-xs text-(--muted)">
                  {{ $t("settings.text.ttsCache.files", { count: ttsCacheFiles }) }} ·
                  {{
                    $t("settings.text.ttsCache.orphan", {
                      count: ttsOrphanFiles,
                      size: ttsOrphanSize,
                    })
                  }}
                </p>
                <p
                  v-if="lastCleanupInfo && lastCleanupInfo.deleted > 0"
                  class="text-xs text-(--improved)"
                >
                  {{ $t("settings.text.ttsCache.lastCleanup", { count: lastCleanupInfo.deleted }) }}
                </p>
                <div class="flex flex-wrap gap-2 pt-2">
                  <button type="button" class="stage-btn" @click="checkTtsCache">
                    <RefreshCw :size="15" />
                    {{ $t("settings.text.ttsCache.check") }}
                  </button>
                  <button
                    type="button"
                    class="stage-btn"
                    :disabled="isCompressing"
                    @click="handleCompressTtsCache"
                  >
                    <FileArchive :size="15" />
                    {{ $t("settings.text.ttsCache.compress") }}
                  </button>
                  <button type="button" class="stage-btn" @click="handleCleanOldTtsCache">
                    <CalendarClock :size="15" />
                    {{ $t("settings.text.ttsCache.cleanOld") }}
                  </button>
                  <button type="button" class="stage-btn" @click="handleClearTtsCache">
                    <Trash2 :size="15" />
                    {{ $t("settings.text.ttsCache.clean") }}
                  </button>
                </div>
                <div v-if="isCompressing" class="space-y-1 pt-2">
                  <div class="flex items-center gap-3">
                    <div
                      class="h-1 flex-1 overflow-hidden rounded-full bg-white/10"
                      role="progressbar"
                      aria-valuemin="0"
                      aria-valuemax="100"
                      :aria-valuenow="compressPercent"
                    >
                      <div
                        class="h-full rounded-full bg-(--stage-accent) transition-[width]"
                        :style="{ width: `${compressPercent}%` }"
                      ></div>
                    </div>
                    <span class="w-10 text-right text-xs text-(--muted) tabular-nums">
                      {{ compressPercent }}%
                    </span>
                  </div>
                  <p class="text-xs text-(--muted)">
                    {{
                      $t("settings.text.ttsCache.compressing", {
                        done: compressDone,
                        total: compressTotal,
                      })
                    }}
                  </p>
                </div>
              </div>
            </GlassRow>
            <GlassRow
              :title="$t('settings.text.back.refreshTts')"
              :desc="$t('settings.text.refreshTts.desc')"
            >
              <button type="button" class="stage-btn" @click="refreshTTS">
                <RefreshCw :size="15" />
                {{ $t("settings.text.refreshTts.button") }}
              </button>
            </GlassRow>
          </div>
        </section>

        <section v-if="isFreeDialogMode">
          <h3 class="stage-caption">{{ $t("settings.text.groups.history") }}</h3>
          <div class="stage-list">
            <GlassRow
              :title="$t('settings.text.back.clearHistory')"
              :desc="$t('settings.text.clearHistory.desc')"
            >
              <button
                type="button"
                class="stage-btn border-red-300/40 text-red-200 hover:bg-red-400/15 hover:text-red-100"
                @click="handleClearHistory"
              >
                <Trash2 :size="15" />
                {{ $t("settings.text.back.clearHistory") }}
              </button>
            </GlassRow>
          </div>
        </section>

        <!-- 仅对话模型选择 Codex 提供商时显示 -->
        <section v-if="showCodexQuota">
          <h3 class="stage-caption">{{ $t("settings.text.codexQuota.title") }}</h3>
          <div class="stage-list space-y-4 px-4 py-4 md:px-5">
            <template v-if="codexLoggedIn && codexDisplayRows.length > 0">
              <div v-for="row in codexDisplayRows" :key="row.label" class="space-y-1.5">
                <div class="flex items-baseline justify-between gap-3 text-sm">
                  <span>{{ row.label }}</span>
                  <span class="font-semibold text-(--stage-accent)">
                    {{
                      $t("settings.text.codexQuota.remaining", {
                        percent: Math.round(row.window.remaining_percent),
                      })
                    }}
                  </span>
                </div>
                <div class="h-1.5 w-full overflow-hidden rounded-full bg-(--track)">
                  <div
                    class="h-full rounded-full bg-(--stage-accent) transition-all duration-300"
                    :style="{ width: `${row.window.remaining_percent}%` }"
                  ></div>
                </div>
                <p v-if="row.window.reset_at" class="text-xs text-(--muted)">
                  {{
                    $t("settings.text.codexQuota.resetAt", {
                      time: formatResetAt(row.window.reset_at),
                    })
                  }}
                </p>
              </div>
            </template>
            <p v-else-if="!codexLoggedIn" class="text-xs leading-relaxed text-(--muted)">
              {{ $t("settings.text.codexQuota.notLoggedIn") }}<br />
              {{ $t("settings.text.codexQuota.loginHint") }}
            </p>
            <p v-if="codexQuotaError" class="text-xs text-red-300">
              {{ $t("settings.text.codexQuota.loadFailed", { error: codexQuotaError }) }}
            </p>
            <p v-if="codexFastMode" class="flex items-center gap-1 text-xs text-(--earned)">
              <Zap :size="12" />
              {{ $t("settings.text.codexQuota.fastModeHint") }}
            </p>
            <button
              type="button"
              class="stage-btn"
              :disabled="codexQuotaLoading"
              @click="refreshCodexQuota"
            >
              <RefreshCw :size="15" :class="{ 'animate-spin': codexQuotaLoading }" />
              {{ $t("settings.text.codexQuota.refresh") }}
            </button>
          </div>
        </section>
      </div>

      <!-- 同步与更新 -->
      <div v-else class="space-y-7">
        <section>
          <h3 class="stage-caption">{{ $t("settings.text.update.title") }}</h3>
          <div class="stage-list">
            <GlassRow :title="$t('settings.text.update.appVersion')">
              <span class="text-base font-semibold">v{{ currentAppVersion }}</span>
            </GlassRow>
            <GlassRow :title="$t('settings.text.update.dataVersion')">
              <span class="text-base font-semibold">v{{ currentDataVersion }}</span>
            </GlassRow>
            <div class="space-y-3 px-4 py-3.5 md:px-5">
              <p v-if="updateStatusText" :class="updateStatusColor" class="text-sm font-medium">
                {{ updateStatusText }}
              </p>
              <div
                v-if="updatePhase === 'downloading'"
                class="h-1.5 w-full overflow-hidden rounded-full bg-(--track)"
              >
                <div
                  class="h-full rounded-full bg-(--stage-accent) transition-all duration-300"
                  :style="{ width: `${downloadProgress}%` }"
                ></div>
              </div>
              <div class="flex flex-wrap gap-2">
                <button
                  type="button"
                  class="stage-btn"
                  :disabled="updateChecking || updatePhase === 'downloading'"
                  @click="handleCheckUpdate"
                >
                  <RefreshCw :size="15" :class="{ 'animate-spin': updateChecking }" />
                  {{
                    updateChecking
                      ? $t("settings.text.update.checking")
                      : $t("settings.text.update.checkButton")
                  }}
                </button>
                <!-- 桌面端：自动更新 -->
                <button
                  v-if="updateAvailable && !isMobileDevice"
                  type="button"
                  class="stage-btn-primary"
                  :disabled="updatePhase === 'downloading'"
                  @click="handleInstallUpdate"
                >
                  {{
                    updatePhase === "downloading"
                      ? $t("settings.text.update.downloading")
                      : $t("settings.text.update.updateTo", { version: updateLatestVersion })
                  }}
                </button>
                <!-- 移动端：跳转浏览器下载 -->
                <button
                  v-if="updateAvailable && isMobileDevice && mobileUpdateInfo"
                  type="button"
                  class="stage-btn-primary"
                  @click="openMobileUpdateLinks"
                >
                  {{ $t("settings.text.update.goDownload", { version: updateLatestVersion }) }}
                </button>
                <button
                  v-if="resourceSyncAvailable && updatePhase !== 'downloading'"
                  type="button"
                  class="stage-btn"
                  @click="handleCheckResourceSync"
                >
                  {{ $t("settings.text.update.syncData") }}
                </button>
              </div>
            </div>
          </div>
        </section>

        <div class="stage-list">
          <GlassRow
            :title="$t('settings.text.lanSync.title')"
            :desc="$t('settings.text.lanSync.desc')"
          >
            <button type="button" class="stage-btn" @click="openLanSync">
              <Wifi :size="15" />
              {{ $t("settings.text.lanSync.open") }}
            </button>
          </GlassRow>
        </div>
      </div>
    </GlassSplit>

    <ResourceSyncDialog
      :visible="showResourceSyncDialog"
      :phase="resourceSyncPhase"
      :sync-info="resourceSyncInfo"
      :error-message="resourceSyncError"
      @apply="handleApplyResourceSync"
      @close="handleResourceSyncClose"
    />
    <LanSyncDialog
      :visible="lanSync.dialogVisible.value"
      :view="lanSyncView"
      :phase="lanSync.phase.value"
      :server-port="lanSync.serverPort.value"
      :peers="lanSync.peers.value"
      :sync-plan="lanSync.syncPlan.value"
      :progress="lanSync.progress.value"
      :last-result="lanSync.lastResult.value"
      :error-message="lanSync.errorMessage.value"
      @close="lanSync.closeDialog()"
      @rescan="lanSync.scanPeers()"
      @pull="
        (peer) => {
          lanSync.selectPeer(peer);
          lanSync.planPull();
        }
      "
      @push="
        (peer) => {
          lanSync.selectPeer(peer);
          lanSync.planPush();
        }
      "
      @confirm="handleLanSyncConfirm"
      @cancel="lanSync.reset()"
      @restart="lanSync.restart()"
    />
  </div>
</template>

<script setup lang="ts">
import {
  codexAuthStatus,
  codexGetQuota,
  type CodexUsage,
  type QuotaWindow,
} from "@/api/services/codex";
import { unlockAchievement } from "@/api/services/achievement";
import {
  clearImportedFontsCache,
  getImportedFonts,
  importFont,
  listSystemFonts,
  registerFontFace,
  type ImportedFontInfo,
} from "@/api/services/font";
import type { WebInitData } from "@/api/services/game-info";
import {
  clearTtsCache,
  cleanOldTtsCache,
  compressTtsCache,
  reactivateTTS,
} from "@/api/services/game-info";
import LanSyncDialog from "@/components/LanSyncDialog.vue";
import ResourceSyncDialog from "@/components/ResourceSyncDialog.vue";
import { useLanSync } from "@/composables/useLanSync";
import { currentZoom, setUiZoom } from "@/composables/useZoom";
import { useUpdater } from "@/composables/useUpdater";
import { eventQueue } from "@/core/events/event-queue";
import { applyWebInitData } from "@/stores/modules/game/actions";
import { useLlmProvidersStore } from "@/stores/modules/llm-providers";
import { isMobile } from "@/utils/platform";
import type { DialogView } from "@/types/lanSync";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  BookOpen,
  CalendarClock,
  ChevronLeft,
  FileArchive,
  House,
  Import,
  LogOut,
  MessageSquareText,
  Palette,
  Pipette,
  RefreshCw,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Wifi,
  Zap,
} from "@lucide/vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { affectionColorModes, useAppearanceStore } from "@/stores/modules/appearance";
import { useRouter } from "vue-router";
import { useGameStore } from "../../../stores/modules/game";
import { useSettingsStore } from "../../../stores/modules/settings";
import { useDialogStore } from "../../../stores/modules/ui/dialog";
import { useRoleArchiveStore } from "../../../stores/modules/ui/role-archive";
import { useUIStore } from "../../../stores/modules/ui/ui";
import { Slider, Text, Toggle } from "../../base";
import GlassRow from "@/components/ui/GlassRow.vue";
import { ACCENT_PRESETS, DEFAULT_ACCENT } from "@/composables/app/useAccentColor";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import { SUPPORTED_LOCALES, setLocale, type AppLocale } from "@/locales";

const router = useRouter();
const { t, locale } = useI18n();
// 模板里不能用 import.meta（模板表达式按非 module 解析），这里提前取出
const isDevMode = import.meta.env.DEV;
const isMobileDevice = isMobile();
const uiStore = useUIStore();
const appearance = useAppearanceStore();
const petColorModeLabel = computed(() =>
  t(appearance.petDarkMode ? "ui.affection.colorModes.dark" : "ui.affection.colorModes.light"),
);
const roleStore = useRoleArchiveStore();
const settingsStore = useSettingsStore();
const gameStore = useGameStore();
const dialogStore = useDialogStore();
const ttsCacheSize = ref("0 B");
const ttsCacheFiles = ref(0);
const ttsOrphanFiles = ref(0);
const ttsOrphanSize = ref("0 B");
const lastCleanupInfo = ref<{ deleted: number; timestamp: number } | null>(null);
const isCompressing = ref(false);
const compressPercent = ref(0);
const compressDone = ref(0);
const compressTotal = ref(0);
let unlistenTtsCompress: UnlistenFn | null = null;
let ttsCacheRefreshTimer: ReturnType<typeof setInterval> | null = null;

const DOCS_URL = "https://slimeboyowo.github.io/LingBlog/blog/projects/ling-chat/develop/";
const SECTIONS = [
  { key: "dialogue", icon: MessageSquareText },
  { key: "style", icon: Palette },
  { key: "extra", icon: Sparkles },
  { key: "sync", icon: RefreshCw },
] as const;
type SectionKey = (typeof SECTIONS)[number]["key"];
const section = ref<SectionKey>("dialogue");
/** 窄屏下目录与正文分屏显示 */
const narrowView = ref<"menu" | "main">("menu");

function openSection(key: SectionKey) {
  section.value = key;
  narrowView.value = "main";
}

/** 主题色，存储时默认色记为空串 */
const accentColor = computed({
  get: () => settingsStore.display.accentColor?.toLowerCase() || DEFAULT_ACCENT,
  set: (val: string) =>
    settingsStore.update("display.accentColor", val.toLowerCase() === DEFAULT_ACCENT ? "" : val),
});
const isCustomAccent = computed(() => !ACCENT_PRESETS.some((p) => p.color === accentColor.value));

/** 轻量模式 demo：先卸载角色舞台让 Pixi/Live2D 释放，再把主窗口隐藏到托盘。
 *  托盘只在桌面端提供，移动端不渲染入口。 */
async function enterLiteMode() {
  uiStore.setLiteMode(true);
  await nextTick();
  await invoke("enter_tray_mode");
}

/** 「对话长度」档位变化事件监听句柄，卸载时解绑 */
let unlistenReplyLength: UnlistenFn | null = null;
/** 读取档位期间若收到变化事件，旧响应不能把新档位盖回去 */
let replyLengthSeq = 0;

// ─── Codex 额度 ────────────────────────────────────────────────
// 只有「对话模型」选择了 Codex 提供商时才显示额度卡片并轮询；
// 切换为其他模型后卡片即时隐藏、轮询停止。
const llmProvidersStore = useLlmProvidersStore();
const showCodexQuota = computed(() => llmProvidersStore.chatProvider?.provider === "codex");
// Fast Mode（service_tier=priority）按 1.5 倍速度消耗额度，开启时在卡片上提示
const codexFastMode = computed(() => llmProvidersStore.chatProvider?.fast_mode === true);
const codexLoggedIn = ref(false);
const codexUsage = ref<CodexUsage | null>(null);
const codexQuotaError = ref("");
const codexQuotaLoading = ref(false);
let codexQuotaTimer: ReturnType<typeof setInterval> | null = null;

interface CodexQuotaRow {
  label: string;
  window: QuotaWindow;
}

// 把主桶与额外桶（如 GPT-5.3-Codex-Spark）按窗口展平成显示行：
// 按 window_seconds 归类（18000=5 小时窗，604800=7 天周窗），
// 不认识的窗口长度也照样显示（后端文案里标注秒数）。
const codexDisplayRows = computed<CodexQuotaRow[]>(() => {
  const usage = codexUsage.value;
  if (!usage) return [];
  const rows: CodexQuotaRow[] = [];
  const pushWindow = (prefix: string, window: QuotaWindow | null) => {
    if (!window) return;
    const suffix =
      window.window_seconds === 18000
        ? t("settings.text.codexQuota.fiveHour")
        : window.window_seconds === 604800
          ? t("settings.text.codexQuota.weekly")
          : `${window.window_seconds}s`;
    rows.push({ label: prefix ? `${prefix} · ${suffix}` : suffix, window });
  };
  pushWindow("", usage.rate_limit.secondary);
  pushWindow("", usage.rate_limit.primary);
  for (const extra of usage.additional) {
    pushWindow(extra.name, extra.quota.secondary);
    pushWindow(extra.name, extra.quota.primary);
  }
  return rows;
});

function formatResetAt(resetAt: number): string {
  return new Date(resetAt * 1000).toLocaleString();
}

async function refreshCodexQuota() {
  if (codexQuotaLoading.value) return;
  codexQuotaLoading.value = true;
  codexQuotaError.value = "";
  try {
    const status = await codexAuthStatus();
    codexLoggedIn.value = status.logged_in;
    codexUsage.value = status.logged_in ? await codexGetQuota() : null;
  } catch (e: any) {
    codexUsage.value = null;
    codexQuotaError.value = String(e?.message ?? e);
  } finally {
    codexQuotaLoading.value = false;
  }
}

// 判断是否在自由对话模式（没有运行剧本）
const isFreeDialogMode = computed(() => gameStore.runningScript === null);

// ─── 更新检查 ────────────────────────────────────────────────

const updater = useUpdater();
const {
  phase: updatePhase,
  appVersion: updateAppVersion,
  errorMessage: updateErrorMessage,
  downloadProgress,
  // 资源同步
  resourceSyncInfo,
  resourceSyncPhase,
  resourceSyncError,
  checkResourceSync,
  applyResourceSync,
  getDataVersion,
  resetResourceSync,
  // 移动端更新
  mobileUpdateInfo,
  checkMobileUpdate,
} = updater;

const currentAppVersion = ref("0.1.0");
const currentDataVersion = ref(0);
const updateLatestVersion = ref("");
const updateChecking = ref(false);
const showResourceSyncDialog = ref(false);
const resourceSyncAvailable = ref(false);

const updateAvailable = computed(
  () => updateLatestVersion.value !== "" && updatePhase.value === "app-update-available",
);

const updateStatusText = computed(() => {
  if (updatePhase.value === "checking") return t("settings.text.update.statusChecking");
  if (updatePhase.value === "downloading")
    return t("settings.text.update.statusDownloading", { progress: downloadProgress.value });
  if (updatePhase.value === "complete") return t("settings.text.update.statusComplete");
  if (updatePhase.value === "error")
    return updateErrorMessage.value || t("settings.text.update.statusError");
  if (updateAvailable.value) return t("settings.text.update.statusAvailable");
  return "";
});

const updateStatusColor = computed(() => {
  if (updatePhase.value === "error") return "text-red-300";
  if (updateAvailable.value) return "text-(--earned)";
  return "text-(--improved)";
});

async function loadAppVersion() {
  try {
    currentAppVersion.value = await getVersion();
  } catch {
    // 使用默认值
  }
}

async function loadDataVersion() {
  currentDataVersion.value = await getDataVersion();
}

/** 进入页面时自动检查一次（静默，失败不弹窗） */
async function autoCheckUpdate() {
  // dev 构建下跳过自动检查，避免每次启动请求更新源
  if (isDevMode) return;
  try {
    const hasUpdate = await updater.checkForUpdates();
    if (hasUpdate) {
      updateLatestVersion.value = updateAppVersion.value;
    }
    // 自动检查失败：重置错误状态，不显示任何提示
  } catch {
    updater.reset();
  }
}

async function handleCheckUpdate() {
  updateChecking.value = true;
  updateLatestVersion.value = "";
  try {
    // 移动端走独立检测链路
    if (isMobile()) {
      const hasUpdate = await checkMobileUpdate();
      if (hasUpdate && mobileUpdateInfo.value) {
        updateLatestVersion.value = mobileUpdateInfo.value.latestVersion;
      }
    } else {
      const hasUpdate = await updater.checkForUpdates();
      if (hasUpdate) {
        updateLatestVersion.value = updateAppVersion.value;
      }
    }
    // 失败或错误状态通过 updatePhase / updateStatusText 内联展示
  } finally {
    updateChecking.value = false;
  }
}

/** 直接安装更新（下载进度+状态全部内联） */
async function handleInstallUpdate() {
  try {
    await updater.installAppUpdate();
    // 成功：phase 变为 'complete'，自动重启
  } catch {
    // 错误通过 phase 内联展示
  }
}

async function handleCheckResourceSync() {
  const hasUpdate = await checkResourceSync();
  if (hasUpdate) {
    showResourceSyncDialog.value = true;
  }
  // 刷新数据版本号
  await loadDataVersion();
}

/** 移动端：打开官方渠道（GitHub Release 页，可看更新说明） */
function openMobileRelease() {
  if (mobileUpdateInfo.value?.releaseUrl) {
    openUrl(mobileUpdateInfo.value.releaseUrl);
  }
}

/** 移动端：打开国内镜像直链（APK 文件） */
function openMobileMirror() {
  if (mobileUpdateInfo.value?.apkUrl) {
    openUrl(mobileUpdateInfo.value.apkUrl);
  }
}

/** 移动端：合并打开两个下载渠道（GitHub + 镜像） */
function openMobileUpdateLinks() {
  openMobileRelease();
  openMobileMirror();
}

async function handleApplyResourceSync(selectedFiles: string[]) {
  await applyResourceSync(selectedFiles);
  // 刷新数据版本号
  await loadDataVersion();
}

function handleResourceSyncClose() {
  showResourceSyncDialog.value = false;
  resetResourceSync();
}

// ─── 局域网同步 ────────────────────────────────────────────────

const lanSync = useLanSync();
const lanSyncView = ref<DialogView>("device-list");

// 监听阶段变化，自动切换视图
watch(
  () => lanSync.phase.value,
  (newPhase) => {
    switch (newPhase) {
      case "idle":
      case "scanning":
        lanSyncView.value = "device-list";
        break;
      case "planning":
        lanSyncView.value = "sync-plan";
        break;
      case "executing":
        lanSyncView.value = "progress";
        break;
      case "complete":
      case "error":
        lanSyncView.value = "result";
        break;
    }
  },
);

async function openLanSync() {
  lanSync.init();
  await lanSync.openDialog();
  lanSyncView.value = "device-list";
}

async function handleLanSyncConfirm() {
  const plan = lanSync.syncPlan.value;
  if (!plan) return;
  lanSyncView.value = "progress";
  if (plan.direction === "pull") {
    await lanSync.executePull();
  } else {
    await lanSync.executePush();
  }
}

// 加载版本号、预检更新和数据同步
loadAppVersion();
loadDataVersion();
autoCheckUpdate();
checkResourceSyncAvailability();

async function checkResourceSyncAvailability() {
  try {
    const info = await checkResourceSync();
    resourceSyncAvailable.value = info;
  } catch {
    resourceSyncAvailable.value = false;
  }
}

const returnToMain = () => {
  uiStore.toggleSettings(false);
  router.push("/");
};

const handleClearHistory = async () => {
  // 提示用户保存
  const confirmed = await dialogStore.confirm(t("settings.text.clearHistory.confirm"));
  if (!confirmed) return;

  // 清空对话会连带停掉正在跑的剧本，它没播完的事件就成了旧会话残留：
  // 先清空队列（会暂停），待状态落地后再 resume，避免它们播进清空后的对话
  eventQueue.clear();

  try {
    // 调用后端重置对话（复用 init_game_status 逻辑）
    const data = await invoke<WebInitData>("clear_conversation");
    applyWebInitData(gameStore.$state, data);
    eventQueue.resume();

    // 重置前端输入状态
    gameStore.currentStatus = "input";
    gameStore.currentLine = "";

    // 重置 UI 状态
    uiStore.currentBackgroundMusic = "None";
    uiStore.currentAvatarAudio = "None";
    uiStore.bgMusicPaused = false;
    uiStore.bgMusicStoped = true;

    // 清除运行中的剧本状态
    gameStore.exitStoryMode();

    uiStore.showNotification({
      type: "success",
      title: t("settings.text.clearHistory.successTitle"),
      message: t("settings.text.clearHistory.successMessage"),
      duration: 3000,
      skipTipsCheck: true,
    });
  } catch (error: any) {
    eventQueue.resume();
    uiStore.showNotification({
      type: "error",
      title: t("settings.text.clearHistory.errorTitle"),
      message: error.message || t("settings.text.clearHistory.errorMessage"),
      duration: 3000,
      skipTipsCheck: true,
    });
  }
};

/** 退出当前剧本：复用清理历史对话链路，停止剧本、重置角色/背景、进入不应期 */
const handleExitScript = async () => {
  const confirmed = await dialogStore.confirm(t("settings.text.exitScript.confirm"));
  if (!confirmed) return;

  // 静默退出：runningScript 置空时不触发剧本完成动画
  gameStore.suppressScriptComplete = true;

  // 清空事件队列（会暂停），待状态落地后再 resume，避免残留事件播进新会话
  eventQueue.clear();

  try {
    // 复用 clear_conversation：内部已停剧本引擎、串行化等 LLM 生成完成、
    // 重置角色为初始角色并重建场景/背景 init 数据
    const data = await invoke<WebInitData>("clear_conversation");
    applyWebInitData(gameStore.$state, data);
    eventQueue.resume();

    // 重置前端输入状态
    gameStore.currentStatus = "input";
    gameStore.currentLine = "";

    // 重置 UI 状态：音乐、角色语音、环境音
    uiStore.currentBackgroundMusic = "None";
    uiStore.currentAvatarAudio = "None";
    uiStore.bgMusicPaused = false;
    uiStore.bgMusicStoped = true;
    uiStore.clearAmbientTracks();

    // 清除运行中的剧本状态（applyWebInitData 已置空，这里兜底）
    gameStore.exitStoryMode();

    // 进入 3 秒不应期，忽略后端推送的台词
    eventQueue.setImmunePeriod(3000);
    eventQueue.resume();

    // 剧本完成动画的 watch 已在 applyWebInitData 后触发，恢复标记
    await nextTick();
    gameStore.suppressScriptComplete = false;

    uiStore.showNotification({
      type: "success",
      title: t("settings.text.exitScript.successTitle"),
      message: t("settings.text.exitScript.successMessage"),
      duration: 3000,
      skipTipsCheck: true,
    });
  } catch (error: any) {
    eventQueue.resume();
    gameStore.suppressScriptComplete = false;
    uiStore.showNotification({
      type: "error",
      title: t("settings.text.exitScript.errorTitle"),
      message: error.message || t("settings.text.exitScript.errorMessage"),
      duration: 3000,
      skipTipsCheck: true,
    });
  }
};

onMounted(async () => {
  // 先挂档位事件：本页被 KeepAlive 缓存，插件连上 MC 改档位时 onMounted 不会再跑，
  // 只能靠后端广播把显示同步过来。
  unlistenReplyLength = await listen<{ mode: ReplyLengthMode }>("reply-length:changed", (event) => {
    const mode = event.payload?.mode;
    if (mode === "short" || mode === "normal" || mode === "free") {
      replyLengthSeq += 1;
      replyLengthMode.value = mode;
    }
  });
  // 回复台词数量档位是运行时状态，单独走命令读取
  void loadReplyLengthMode();
  checkTtsCache();
  loadLastTtsCleanup();
  // 旧缓存压缩进度事件：完成后自动刷新缓存信息
  unlistenTtsCompress = await listen<TtsCompressEvent>("tts:compress", onTtsCompress);
  // 系统字体列表改为展开下拉时再加载：几百个 option 在页面首次布局时会明显拖慢
  // 加载已导入字体列表
  void loadImportedFonts();
  // 每 30 秒自动刷新一次 TTS 缓存信息，频率适中不浪费资源
  ttsCacheRefreshTimer = setInterval(() => {
    checkTtsCache();
  }, 30000);
  // Codex 额度卡片依赖对话模型的提供商类型，先确保模型列表已加载
  if (!llmProvidersStore.loaded) {
    await llmProvidersStore.load();
  }
  // Codex 额度：对话模型是 Codex 时才查，之后每 60 秒轮询
  if (showCodexQuota.value) {
    refreshCodexQuota();
    startCodexQuotaPolling();
  }
});

// 对话模型切到/切出 Codex 时，即时显隐卡片并启停轮询
watch(showCodexQuota, (show) => {
  if (show) {
    refreshCodexQuota();
    startCodexQuotaPolling();
  } else {
    stopCodexQuotaPolling();
  }
});

function startCodexQuotaPolling() {
  stopCodexQuotaPolling();
  codexQuotaTimer = setInterval(() => {
    refreshCodexQuota();
  }, 60000);
}

function stopCodexQuotaPolling() {
  if (codexQuotaTimer) {
    clearInterval(codexQuotaTimer);
    codexQuotaTimer = null;
  }
}

onUnmounted(() => {
  if (ttsCacheRefreshTimer) {
    clearInterval(ttsCacheRefreshTimer);
    ttsCacheRefreshTimer = null;
  }
  stopCodexQuotaPolling();
  unlistenReplyLength?.();
  unlistenReplyLength = null;
  unlistenTtsCompress?.();
  unlistenTtsCompress = null;
});

function loadLastTtsCleanup() {
  try {
    const raw = localStorage.getItem("lingchat:last_tts_cleanup");
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed.deleted === "number") {
        lastCleanupInfo.value = {
          deleted: parsed.deleted,
          timestamp: parsed.timestamp ?? 0,
        };
      }
    }
  } catch (error: any) {
    console.error("读取 TTS 清理记录失败:", error);
  }
}

// 使用 settings store 的文字速度
const textSpeed = computed({
  get: () => settingsStore.textSpeed,
  set: (val: number) => settingsStore.update("text.speed", val),
});

// 使用 settings store 的自动推进延迟（毫秒）
const autoAdvanceDelay = computed({
  get: () => settingsStore.autoAdvanceDelay,
  set: (val: number) => settingsStore.update("text.autoAdvanceDelay", val),
});

// 台词合并阈值（字符数，仅计聊天文本；0=关闭合并）
const mergeLineThreshold = computed({
  get: () => settingsStore.text.mergeLineThreshold,
  set: (val: number) => settingsStore.update("text.mergeLineThreshold", val),
});

// 台词合并续打延迟（ms）
const mergeLineDelay = computed({
  get: () => settingsStore.text.mergeLineDelay,
  set: (val: number) => settingsStore.update("text.mergeLineDelay", val),
});

// 台词合并时动作文本的处理方式：append=接在后面显示（| 分隔）/ replace=独立显示本次动作
const MERGE_MOTION_MODES = ["append", "replace"] as const;
const ZOOM_PRESETS = [
  { key: "small", value: 0.8 },
  { key: "medium", value: 1 },
  { key: "large", value: 1.2 },
] as const;
const mergeMotionMode = computed<"append" | "replace">({
  get: () => settingsStore.text.mergeMotionMode ?? "append",
  set: (val) => settingsStore.update("text.mergeMotionMode", val),
});

// ─── 回复台词数量档位 ────────────────────────────────────────
// 这是随存档保存的运行时状态（存在存档全局变量里），不是应用配置，
// 因此走专用命令读写；不要改用 getEnvConfigByKey —— 配置树里没有这个键。
const REPLY_LENGTH_OPTIONS = [
  { value: "short", labelKey: "settings.text.replyLength.short" },
  { value: "normal", labelKey: "settings.text.replyLength.normal" },
  { value: "free", labelKey: "settings.text.replyLength.free" },
] as const;
type ReplyLengthMode = (typeof REPLY_LENGTH_OPTIONS)[number]["value"];
// null = 当前不可调整（尚未进入对话 / 剧本模式 / 剧本编辑器试玩中）
const replyLengthMode = ref<ReplyLengthMode | null>(null);
const replyLengthSaving = ref(false);

async function loadReplyLengthMode() {
  const seq = replyLengthSeq;
  try {
    const mode = await invoke<ReplyLengthMode | null>("get_reply_length_mode");
    // 读取期间若收到过档位变化事件，以事件为准，别让旧快照盖回去
    if (seq === replyLengthSeq) replyLengthMode.value = mode;
  } catch (e) {
    console.warn("读取回复台词数量档位失败:", e);
    if (seq === replyLengthSeq) replyLengthMode.value = null;
  }
}

async function setReplyLengthMode(mode: ReplyLengthMode) {
  if (replyLengthSaving.value || replyLengthMode.value === mode) return;
  const previous = replyLengthMode.value;
  replyLengthSaving.value = true;
  try {
    replyLengthMode.value = await invoke<ReplyLengthMode>("set_reply_length_mode", { mode });
    if (replyLengthMode.value === "short") {
      unlockAchievement("reply_length_short").catch(console.error);
    }
  } catch (e) {
    // 后端拒绝（剧本模式 / 未进入对话等）时回滚显示，避免出现「看起来切了其实没生效」
    replyLengthMode.value = previous;
    console.error("切换回复台词数量失败:", e);
    dialogStore.alert(t("settings.text.replyLength.failed"));
  } finally {
    replyLengthSaving.value = false;
  }
}

// ─── 界面字体选择 ───────────────────────────────────────────
const systemFonts = ref<string[]>([]);
const importedFonts = ref<ImportedFontInfo[]>([]);
const fontsLoading = ref(false);
const fontFamily = computed({
  get: () => settingsStore.text.fontFamily ?? "",
  set: (val: string) => settingsStore.update("text.fontFamily", val),
});
const SOFTWARE_DEFAULT_STACK =
  "-apple-system, BlinkMacSystemFont, 'Segoe UI', 'Microsoft YaHei', Roboto, 'Helvetica Neue', Arial, sans-serif";
const demoFontFamily = computed(() =>
  fontFamily.value ? `'${fontFamily.value}'` : SOFTWARE_DEFAULT_STACK,
);
async function loadSystemFonts() {
  fontsLoading.value = true;
  try {
    const list = await listSystemFonts();
    const zh = list.filter((n) => /[一-鿿぀-ヿ]/.test(n));
    const rest = list.filter((n) => !zh.includes(n));
    systemFonts.value = [...zh, ...rest];
  } finally {
    fontsLoading.value = false;
  }
}

// 系统字体列表只在用户要展开下拉时才枚举，避免设置页首屏渲染几百个 option
let systemFontsRequested = false;
function ensureSystemFonts() {
  if (systemFontsRequested) return;
  systemFontsRequested = true;
  void loadSystemFonts();
}

// ─── 导入字体 ───────────────────────────────────────────────
async function loadImportedFonts() {
  try {
    const list = await getImportedFonts();
    importedFonts.value = list;
  } catch (e) {
    console.error("加载导入字体列表失败:", e);
    importedFonts.value = [];
  }
}

async function handleImportFont() {
  const selected = await openDialog({
    multiple: false,
    filters: [{ name: "字体文件", extensions: ["ttf", "otf", "woff", "woff2"] }],
  });
  if (!selected) return;

  const filePath = typeof selected === "string" ? selected : (selected as any).path;
  if (!filePath) return;

  try {
    const result = await importFont(filePath);
    registerFontFace(result.font_family, result.file_path);
    clearImportedFontsCache();
    await loadImportedFonts();
    // 发生自动修正时弹顶部 amber notice 提示用户
    if (result.was_corrected) {
      const originalExt = result.original_name.split(".").pop() || "";
      roleStore.showCorrected({
        title: t("ui.notice.autoCorrected.title"),
        message: t("ui.notice.autoCorrected.font", {
          original: result.original_name,
          originalExt,
          detected: result.detected_kind,
          corrected: result.actual_name,
        }),
      });
    }
    uiStore.showNotification({
      type: "success",
      title: "字体导入成功",
      message: `字体 "${result.font_family}" 已导入`,
      duration: 3000,
      skipTipsCheck: true,
    });
  } catch (error: any) {
    const rawMsg = typeof error === "string" ? error : error?.message || String(error);
    const translated =
      rawMsg === "FONT_INVALID_FORMAT" ? t("ui.fontImport.errors.FONT_INVALID_FORMAT") : rawMsg;
    uiStore.showNotification({
      type: "error",
      title: "字体导入失败",
      message: translated,
      duration: 3000,
      skipTipsCheck: true,
    });
  }
}

// 文字样本速度（响应式）
const textSpeedSample = ref<number>(settingsStore.textSpeed);

const textSpeedChange = (data: number) => {
  settingsStore.update("text.speed", data);
  textSpeedSample.value = data;
};

const toggleSedentaryReminder = (data: boolean) => {
  settingsStore.update("text.sedentaryReminder", data);
};

const toggleInputDock = (data: boolean) => {
  settingsStore.update("text.inputDock", data);
};

const openWebsite = (url: string) => {
  openUrl(url);
};

const refreshTTS = async () => {
  try {
    await reactivateTTS();
    await dialogStore.alert(t("settings.text.refreshTts.success"));
  } catch (error) {
    await dialogStore.alert(t("settings.text.refreshTts.error"));
  }
};

const handleCleanOldTtsCache = async () => {
  try {
    const result = await cleanOldTtsCache();
    await checkTtsCache();
    uiStore.showNotification({
      type: result.success ? "success" : "warning",
      title: result.success
        ? t("settings.text.ttsCache.cleanSuccess")
        : t("settings.text.ttsCache.cleanDone"),
      message: result.message,
      duration: 3000,
      skipTipsCheck: true,
    });
  } catch (error: any) {
    uiStore.showNotification({
      type: "error",
      title: t("settings.text.ttsCache.cleanErrorTitle"),
      message: error.message || t("settings.text.ttsCache.cleanErrorMessage"),
      duration: 3000,
      skipTipsCheck: true,
    });
  }
};

const handleClearTtsCache = async () => {
  try {
    const result = await clearTtsCache();
    await checkTtsCache();
    uiStore.showNotification({
      type: result.success ? "success" : "warning",
      title: result.success
        ? t("settings.text.ttsCache.cleanSuccess")
        : t("settings.text.ttsCache.cleanDone"),
      message: result.message,
      duration: 3000,
      skipTipsCheck: true,
    });
  } catch (error: any) {
    uiStore.showNotification({
      type: "error",
      title: t("settings.text.ttsCache.cleanErrorTitle"),
      message: error.message || t("settings.text.ttsCache.cleanErrorMessage"),
      duration: 3000,
      skipTipsCheck: true,
    });
  }
};

/** 后端 tts:compress 进度事件载荷 */
interface TtsCompressEvent {
  type: string;
  phase: "progress" | "done";
  done: number;
  total: number;
  converted: number;
  failed: number;
  savedBytes: number;
}

const handleCompressTtsCache = async () => {
  try {
    isCompressing.value = true;
    compressPercent.value = 0;
    compressDone.value = 0;
    compressTotal.value = 0;
    const result = await compressTtsCache();
    compressTotal.value = result.total;
    if (result.total === 0) {
      isCompressing.value = false;
      uiStore.showNotification({
        type: "success",
        title: t("settings.text.ttsCache.compressDone"),
        message: t("settings.text.ttsCache.compressNone"),
        duration: 3000,
        skipTipsCheck: true,
      });
    }
  } catch (error: any) {
    isCompressing.value = false;
    compressPercent.value = 0;
    compressDone.value = 0;
    compressTotal.value = 0;
    uiStore.showNotification({
      type: "error",
      title: t("settings.text.ttsCache.compressFailed"),
      message: error.message || t("settings.text.ttsCache.compressErrorMessage"),
      duration: 3000,
      skipTipsCheck: true,
    });
  }
};

function onTtsCompress(event: { payload: TtsCompressEvent }) {
  const p = event.payload;
  if (p.total === 0) {
    isCompressing.value = false;
    compressPercent.value = 0;
    compressDone.value = 0;
    compressTotal.value = 0;
    return;
  }
  compressDone.value = p.done;
  compressTotal.value = p.total;
  compressPercent.value = Math.min(100, Math.round((p.done / p.total) * 100));
  if (p.phase === "done") {
    isCompressing.value = false;
    compressPercent.value = 100;
    void checkTtsCache();
    uiStore.showNotification({
      type: p.failed > 0 ? "warning" : "success",
      title: t("settings.text.ttsCache.compressDone"),
      message: t("settings.text.ttsCache.compressSummary", {
        converted: p.converted,
        failed: p.failed,
        saved: formatBytes(p.savedBytes),
      }),
      duration: 5000,
      skipTipsCheck: true,
    });
  } else {
    isCompressing.value = true;
  }
}

async function checkTtsCache() {
  try {
    const result = await invoke<{
      size: number;
      files: number;
      orphan_size: number;
      orphan_files: number;
    }>("get_tts_cache_info");
    ttsCacheFiles.value = result.files;
    ttsCacheSize.value = formatBytes(result.size);
    ttsOrphanFiles.value = result.orphan_files;
    ttsOrphanSize.value = formatBytes(result.orphan_size);
  } catch (error: any) {
    console.error("获取TTS缓存信息失败:", error);
    ttsCacheSize.value = t("settings.text.ttsCache.unknown");
    ttsCacheFiles.value = 0;
    ttsOrphanFiles.value = 0;
    ttsOrphanSize.value = t("settings.text.ttsCache.unknown");
  }
}

function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + " " + sizes[i];
}
</script>
