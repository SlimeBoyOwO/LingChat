<template>
  <div class="space-y-7">
    <GlassSection>
      <GlassRow
        :title="t('settings.tts.switch.label')"
        :desc="
          localTtsEnabled ? t('settings.tts.switch.enabled') : t('settings.tts.switch.disabled')
        "
      >
        <Toggle
          :checked="localTtsEnabled"
          :disabled="savingLocalTts"
          @change="saveLocalTtsSwitch"
        />
      </GlassRow>

      <div class="flex flex-wrap items-center gap-x-8 gap-y-3 px-4 py-3.5 md:px-5">
        <div class="flex items-center gap-2.5">
          <span
            class="size-2 shrink-0 rounded-full"
            :class="
              engineLoading ? 'bg-(--earned)' : status?.ready ? 'bg-(--improved)' : 'bg-red-400'
            "
          ></span>
          <div>
            <p class="text-xs text-(--muted)">{{ t("settings.tts.engine.label") }}</p>
            <p class="text-sm font-medium">
              {{
                engineLoading
                  ? t("settings.tts.engine.loading")
                  : status?.ready
                    ? t("settings.tts.engine.ready")
                    : t("settings.tts.engine.notReady")
              }}
            </p>
          </div>
        </div>
        <div class="flex items-center gap-1.5">
          <div>
            <p class="text-xs text-(--muted)">{{ t("settings.tts.deberta.label") }}</p>
            <p
              class="text-sm font-medium"
              :class="status?.deberta_installed ? 'text-(--improved)' : 'text-red-300'"
            >
              {{
                status?.deberta_installed
                  ? t("settings.tts.deberta.installed")
                  : t("settings.tts.deberta.missing")
              }}
            </p>
          </div>
          <button
            type="button"
            class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-40"
            :title="t('settings.tts.deberta.delete')"
            :aria-label="t('settings.tts.deberta.delete')"
            :disabled="!status?.deberta_installed || busyAction !== null"
            @click="removeDeberta"
          >
            <Trash2 :size="15" />
          </button>
        </div>
        <div>
          <p class="text-xs text-(--muted)">{{ t("settings.tts.voices.label") }}</p>
          <p class="text-sm font-medium">
            {{ t("settings.tts.voices.count", { count: snapshot.voices.length }) }}
          </p>
        </div>
        <button
          type="button"
          class="stage-icon-btn ms-auto disabled:pointer-events-none disabled:opacity-40"
          :title="t('settings.tts.refresh')"
          :aria-label="t('settings.tts.refresh')"
          :disabled="loading"
          @click="refreshAll"
        >
          <RefreshCw :size="16" :class="{ 'animate-spin': loading }" />
        </button>
      </div>

      <div
        v-if="status && !status.deberta_installed"
        class="flex items-start gap-2 px-4 py-3 text-sm text-red-300 md:px-5"
      >
        <CircleAlert :size="16" class="mt-0.5 shrink-0" />
        <span>{{ t("settings.tts.deberta.warning") }}</span>
      </div>

      <!-- 推理设备：DirectML（Windows）/ WebGPU（Linux）支持 GPU；Android/macOS 只有 CPU，隐藏 -->
      <GlassRow v-if="isWindows || isLinux" :title="t('settings.tts.device.label')">
        <select
          v-model="inferenceDevice"
          class="stage-field w-56 max-w-full cursor-pointer py-2"
          :disabled="savingDevice"
          @change="saveInferenceDevice"
        >
          <option value="cpu">{{ t("settings.tts.device.cpu") }}</option>
          <option value="gpu">
            {{ isWindows ? t("settings.tts.device.gpu") : t("settings.tts.device.gpuWebgpu") }}
          </option>
          <option v-for="dev in gpuDevices" :key="dev.id" :value="`device:${dev.id}`">
            {{ dev.name }}
          </option>
        </select>
      </GlassRow>
    </GlassSection>

    <p
      v-if="notice"
      class="flex items-start gap-2 rounded-lg px-4 py-2.5 text-sm"
      :class="
        notice.kind === 'error'
          ? 'bg-red-400/15 text-red-300'
          : 'bg-(--improved)/12 text-(--improved)'
      "
    >
      <CircleAlert v-if="notice.kind === 'error'" :size="16" class="mt-0.5 shrink-0" />
      <CircleCheck v-else :size="16" class="mt-0.5 shrink-0" />
      <span>{{ notice.text }}</span>
    </p>

    <GlassSection
      v-if="catalog.length > 0"
      :title="t('settings.tts.download.title')"
      :desc="t('settings.tts.download.subtitle')"
    >
      <div v-for="asset in catalog" :key="asset.id" class="space-y-2 px-4 py-3.5 md:px-5">
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <div class="min-w-0 flex-1 basis-48">
            <p class="text-sm font-medium">{{ asset.display_name }}</p>
            <p class="mt-1 text-xs text-(--muted)">
              {{ asset.source }} · {{ formatBytes(asset.size_bytes) }} · {{ asset.language }}
            </p>
          </div>
          <button
            type="button"
            class="stage-btn"
            :disabled="downloadingId === asset.id || rowState(asset.id) === 'installed'"
            @click="triggerDownload(asset.id)"
          >
            <LoaderCircle v-if="downloadingId === asset.id" :size="15" class="animate-spin" />
            <Check v-else-if="rowState(asset.id) === 'installed'" :size="15" />
            <FileDown v-else :size="15" />
            {{ rowLabel(asset.id) }}
          </button>
        </div>
        <div v-if="progressByAsset[asset.id] !== undefined" class="flex items-center gap-3">
          <div
            class="h-1 flex-1 overflow-hidden rounded-full bg-white/10"
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="Math.round(progressByAsset[asset.id] ?? 0)"
          >
            <div
              class="h-full rounded-full bg-(--stage-accent) transition-[width]"
              :style="{ width: `${progressByAsset[asset.id]}%` }"
            ></div>
          </div>
          <span class="w-10 text-right text-xs text-(--muted) tabular-nums">
            {{ Math.round(progressByAsset[asset.id] ?? 0) }}%
          </span>
        </div>
        <p v-if="downloadError[asset.id]" class="text-xs text-red-300">
          {{ downloadError[asset.id] }}
        </p>
      </div>
    </GlassSection>

    <GlassSection :title="t('settings.tts.import.title')" :desc="t('settings.tts.import.subtitle')">
      <div class="flex flex-wrap gap-2 px-4 py-3.5 md:px-5">
        <input
          v-model="importVoiceId"
          class="stage-field min-w-40 flex-1 py-2"
          maxlength="64"
          :placeholder="t('settings.tts.import.voiceIdPlaceholder')"
          :aria-label="t('settings.tts.import.voiceIdPlaceholder')"
        />
        <button type="button" class="stage-btn" :disabled="busyAction !== null" @click="pickVoice">
          <FileArchive :size="15" />
          {{ t("settings.tts.import.voice") }}
        </button>
      </div>
      <GlassRow
        v-if="voicesMissingStyleVectors.length > 0"
        :title="t('settings.tts.styleVectors.title')"
        :desc="t('settings.tts.styleVectors.subtitle')"
        stack
      >
        <div class="flex flex-wrap gap-2">
          <select
            v-model="styleVectorsTarget"
            class="stage-field min-w-40 flex-1 cursor-pointer py-2 sm:max-w-72"
            :disabled="busyAction !== null"
          >
            <option value="">{{ t("settings.tts.styleVectors.placeholder") }}</option>
            <option
              v-for="voice in voicesMissingStyleVectors"
              :key="voice.voice_id"
              :value="voice.voice_id"
            >
              {{ voice.display_name || voice.voice_id }} ({{ voice.voice_id }})
            </option>
          </select>
          <button
            type="button"
            class="stage-btn"
            :disabled="busyAction !== null || !styleVectorsTarget"
            @click="pickStyleVectors"
          >
            <FileJson :size="15" />
            {{ t("settings.tts.styleVectors.import") }}
          </button>
        </div>
      </GlassRow>
    </GlassSection>

    <GlassSection
      :title="t('settings.tts.installed.title')"
      :desc="t('settings.tts.installed.subtitle', { count: snapshot.voices.length })"
    >
      <p v-if="snapshot.voices.length === 0" class="py-6 text-center text-sm text-(--muted)">
        {{ t("settings.tts.installed.empty") }}
      </p>
      <div
        v-for="voice in snapshot.voices"
        :key="voice.voice_id"
        class="flex items-center gap-3 px-4 py-3 md:px-5"
      >
        <div class="min-w-0 flex-1">
          <p class="truncate text-sm font-medium">{{ voice.display_name || voice.voice_id }}</p>
          <p class="mt-1 flex min-w-0 items-center gap-2 text-xs text-(--muted)">
            <span class="truncate">
              {{ voice.voice_id }} · {{ voice.kind.toUpperCase() }} ·
              {{ formatBytes(voice.size_bytes) }}
            </span>
            <span
              class="shrink-0 rounded px-1.5 py-px text-[11px]"
              :class="
                voice.kind === 'sbv2' || voice.has_style_vectors
                  ? 'bg-(--improved)/12 text-(--improved)'
                  : 'bg-red-400/15 text-red-300'
              "
            >
              {{ styleVectorsLabel(voice) }}
            </span>
          </p>
        </div>
        <button
          type="button"
          class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-40"
          :title="t('settings.tts.installed.deleteVoice')"
          :aria-label="t('settings.tts.installed.deleteVoice')"
          :disabled="busyAction !== null"
          @click="removeVoice(voice)"
        >
          <Trash2 :size="15" />
        </button>
      </div>
    </GlassSection>

    <GlassSection
      :title="t('settings.tts.preview.title')"
      :desc="t('settings.tts.preview.subtitle')"
    >
      <div class="px-4 py-3.5 md:px-5">
        <textarea
          v-model="previewText"
          class="stage-field min-h-28 resize-y"
          maxlength="500"
          :placeholder="t('settings.tts.preview.placeholder')"
          :disabled="!status?.ready"
        ></textarea>
      </div>
      <GlassRow :title="t('settings.tts.preview.voiceModel')">
        <select
          v-model="previewVoice"
          class="stage-field w-56 max-w-full cursor-pointer py-2"
          :disabled="!status?.ready"
        >
          <option value="">{{ t("settings.tts.preview.select") }}</option>
          <option v-for="voice in snapshot.voices" :key="voice.voice_id" :value="voice.voice_id">
            {{ voice.display_name || voice.voice_id }}
          </option>
        </select>
      </GlassRow>
      <GlassRow
        :title="t('settings.tts.preview.lengthScale', { value: previewSpeed.toFixed(2) })"
        stack
      >
        <Slider v-model="previewSpeed" :min="0.5" :max="2" :step="0.05" />
      </GlassRow>
      <GlassRow
        :title="t('settings.tts.preview.randomness', { value: previewSdp.toFixed(2) })"
        stack
      >
        <Slider v-model="previewSdp" :min="0" :max="1" :step="0.05" />
      </GlassRow>
      <div class="flex flex-wrap items-center gap-3 px-4 py-3.5 md:px-5">
        <button
          type="button"
          class="stage-btn-primary"
          :disabled="!canPreview || previewing"
          @click="runPreview"
        >
          <LoaderCircle v-if="previewing" :size="15" class="animate-spin" />
          <Play v-else :size="15" />
          {{
            previewing ? t("settings.tts.preview.generating") : t("settings.tts.preview.generate")
          }}
        </button>
        <audio ref="audioRef" controls class="h-9 min-w-48 flex-1" />
      </div>
    </GlassSection>

    <!-- 云端语音克隆 TTS（CosyVoice） -->
    <div class="space-y-7 border-t border-(--rule) pt-7">
      <div class="flex items-start gap-3 px-1">
        <Mic2 :size="18" class="mt-0.5 shrink-0 text-(--stage-accent)" />
        <div class="min-w-0">
          <h3 class="text-base font-semibold">{{ t("settings.tts.cosyvoice.title") }}</h3>
          <p class="mt-1 text-xs leading-relaxed text-(--muted)">
            {{ t("settings.tts.cosyvoice.subtitle") }}
          </p>
        </div>
      </div>

      <GlassSection>
        <div class="flex flex-wrap items-center gap-2 px-4 py-3.5 md:px-5">
          <KeyRound :size="16" class="shrink-0 text-(--muted)" />
          <input
            v-model="cosyKey"
            type="password"
            class="stage-field min-w-40 flex-1 py-2 sm:max-w-80"
            :placeholder="
              cosyKeyConfigured
                ? t('settings.tts.cosyvoice.keyConfigured')
                : t('settings.tts.cosyvoice.keyPlaceholder')
            "
            :disabled="cosyKeyConfigured"
          />
          <button
            v-if="cosyKeyConfigured"
            type="button"
            class="stage-btn"
            @click="cosyKeyConfigured = false"
          >
            <KeyRound :size="15" />
            {{ t("settings.tts.cosyvoice.keyChange") }}
          </button>
          <button
            v-else
            type="button"
            class="stage-btn-primary"
            :disabled="!cosyKey.trim()"
            @click="saveCosyKey"
          >
            {{ t("settings.tts.cosyvoice.keySave") }}
          </button>
        </div>
      </GlassSection>

      <GlassSection :title="t('settings.tts.cosyvoice.voicesLabel', { count: cosyVoices.length })">
        <p v-if="cosyVoices.length === 0" class="py-6 text-center text-sm text-(--muted)">
          {{ t("settings.tts.cosyvoice.voicesEmpty") }}
        </p>
        <div
          v-for="voice in cosyVoices"
          :key="voice.voice_id"
          class="flex items-center gap-3 px-4 py-3 md:px-5"
        >
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm font-medium">{{ voice.name }}</p>
            <p class="mt-1 truncate text-xs text-(--muted)">
              {{ voice.voice_id }} · {{ voice.model }}
            </p>
            <p class="mt-1 flex items-center gap-2 text-xs">
              <span :class="statusClass(voice.status)">{{ statusLabel(voice.status) }}</span>
              <button
                v-if="statusPaused.has(voice.voice_id)"
                type="button"
                class="stage-btn px-2 py-0.5 text-xs"
                @click="retryVoiceStatus(voice.voice_id)"
              >
                {{ t("settings.tts.cosyvoice.retryStatus") }}
              </button>
            </p>
          </div>
          <button
            type="button"
            class="stage-icon-btn disabled:pointer-events-none disabled:opacity-40"
            :title="t('settings.tts.cosyvoice.previewVoice')"
            :aria-label="t('settings.tts.cosyvoice.previewVoice')"
            :disabled="cosyRegistering"
            @click="previewVoiceFrom(voice)"
          >
            <Play :size="15" />
          </button>
          <button
            type="button"
            class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-40"
            :title="t('settings.tts.cosyvoice.deleteVoice')"
            :aria-label="t('settings.tts.cosyvoice.deleteVoice')"
            :disabled="cosyRegistering"
            @click="removeCosyVoice(voice)"
          >
            <Trash2 :size="15" />
          </button>
        </div>
      </GlassSection>

      <GlassSection
        :title="t('settings.tts.cosyvoice.importTitle')"
        :desc="t('settings.tts.cosyvoice.importSubtitle')"
      >
        <GlassRow :title="t('settings.tts.cosyvoice.voiceNameLabel')">
          <input
            v-model="cosyVoiceName"
            class="stage-field w-56 max-w-full py-2"
            maxlength="32"
            :placeholder="t('settings.tts.cosyvoice.voiceNamePlaceholder')"
            :disabled="!cosyKeyConfigured || cosyRegistering"
          />
        </GlassRow>
        <GlassRow :title="t('settings.tts.cosyvoice.languageLabel')">
          <select
            v-model="cosyLang"
            class="stage-field w-56 max-w-full cursor-pointer py-2"
            :disabled="!cosyKeyConfigured || cosyRegistering"
          >
            <option v-for="lang in COSYVOICE_LANGUAGES" :key="lang" :value="lang">
              {{ t(`settings.tts.cosyvoice.languages.${lang}`) }}
            </option>
          </select>
        </GlassRow>
        <div class="space-y-3 px-4 py-3.5 md:px-5">
          <div class="flex flex-wrap items-center gap-2">
            <button
              type="button"
              class="stage-btn min-w-0"
              :disabled="!cosyKeyConfigured || cosyRegistering"
              @click="pickCosySample"
            >
              <FileArchive :size="15" class="shrink-0" />
              <span class="max-w-60 truncate">
                {{
                  cosySamplePath
                    ? cosySamplePath.split(/[\\/]/).pop()
                    : t("settings.tts.cosyvoice.pickSample")
                }}
              </span>
            </button>
            <button
              type="button"
              class="stage-btn-primary"
              :disabled="!cosyKeyConfigured || cosyRegistering || !cosySamplePath"
              @click="registerCosyVoice()"
            >
              <LoaderCircle v-if="cosyRegistering" :size="15" class="animate-spin" />
              <Mic2 v-else :size="15" />
              {{
                cosyRegistering
                  ? t("settings.tts.cosyvoice.registering")
                  : t("settings.tts.cosyvoice.register")
              }}
            </button>
          </div>
          <p class="text-xs leading-relaxed text-(--muted)">
            {{ t("settings.tts.cosyvoice.importHint") }}
          </p>
        </div>
      </GlassSection>

      <GlassSection
        :title="t('settings.tts.cosyvoice.previewTitle')"
        :desc="t('settings.tts.cosyvoice.previewSubtitle')"
      >
        <div class="px-4 py-3.5 md:px-5">
          <textarea
            v-model="previewText"
            class="stage-field min-h-28 resize-y"
            maxlength="500"
            :placeholder="t('settings.tts.cosyvoice.previewPlaceholder')"
            :disabled="!cosyKeyConfigured"
          ></textarea>
        </div>
        <GlassRow :title="t('settings.tts.cosyvoice.previewVoiceLabel')">
          <select
            v-model="cosyPreviewVoice"
            class="stage-field w-56 max-w-full cursor-pointer py-2"
            :disabled="!cosyKeyConfigured"
          >
            <option value="">{{ t("settings.tts.cosyvoice.previewSelect") }}</option>
            <option v-for="voice in cosyVoices" :key="voice.voice_id" :value="voice.voice_id">
              {{ voice.name }}
            </option>
          </select>
        </GlassRow>
        <div class="flex flex-wrap items-center gap-3 px-4 py-3.5 md:px-5">
          <button
            type="button"
            class="stage-btn-primary"
            :disabled="!cosyKeyConfigured || !cosyPreviewVoice || cosyPreviewing"
            @click="runCosyPreview"
          >
            <LoaderCircle v-if="cosyPreviewing" :size="15" class="animate-spin" />
            <Play v-else :size="15" />
            {{
              cosyPreviewing
                ? t("settings.tts.cosyvoice.generating")
                : t("settings.tts.cosyvoice.generate")
            }}
          </button>
          <audio ref="cosyAudioRef" controls class="h-9 min-w-48 flex-1" />
        </div>
      </GlassSection>
    </div>

    <!-- MiniMax TTS 自定义音色 -->
    <div class="space-y-7 border-t border-(--rule) pt-7">
      <div class="flex items-start gap-3 px-1">
        <Mic2 :size="18" class="mt-0.5 shrink-0 text-(--stage-accent)" />
        <div class="min-w-0">
          <h3 class="text-base font-semibold">{{ t("settings.tts.minimax.title") }}</h3>
          <p class="mt-1 text-xs leading-relaxed text-(--muted)">
            {{ t("settings.tts.minimax.subtitle") }}
          </p>
        </div>
      </div>

      <GlassSection>
        <GlassRow
          :title="t('settings.tts.minimax.reuseLabel')"
          :desc="t('settings.tts.minimax.reuseDesc')"
        >
          <Toggle
            :checked="minimaxReuse"
            :disabled="minimaxSaving"
            @change="(v: boolean) => saveMinimaxReuse(v)"
          />
        </GlassRow>
        <div v-if="!minimaxReuse" class="flex flex-wrap items-center gap-2 px-4 py-3.5 md:px-5">
          <KeyRound :size="16" class="shrink-0 text-(--muted)" />
          <input
            v-model="minimaxKey"
            type="password"
            class="stage-field min-w-40 flex-1 py-2 sm:max-w-80"
            autocomplete="off"
            spellcheck="false"
            :placeholder="
              minimaxKeyConfigured
                ? t('settings.tts.minimax.keyConfigured')
                : t('settings.tts.minimax.keyPlaceholder')
            "
            :disabled="minimaxKeyConfigured || minimaxSaving"
          />
          <button
            v-if="minimaxKeyConfigured"
            type="button"
            class="stage-btn"
            :disabled="minimaxSaving"
            @click="minimaxKeyConfigured = false"
          >
            <KeyRound :size="15" />
            {{ t("settings.tts.minimax.keyChange") }}
          </button>
          <button
            v-else
            type="button"
            class="stage-btn-primary"
            :disabled="!minimaxKey.trim() || minimaxSaving"
            @click="saveMinimaxKey"
          >
            {{ t("settings.tts.minimax.keySave") }}
          </button>
        </div>
        <p class="px-4 pb-3.5 text-xs leading-relaxed text-(--muted) md:px-5">
          {{ t("settings.tts.minimax.configHint", { url: minimaxApiUrl, model: minimaxModel }) }}
        </p>
      </GlassSection>

      <GlassSection
        :title="t('settings.tts.minimax.voicesLabel', { count: minimaxCustomVoices.length })"
      >
        <p v-if="minimaxCustomVoices.length === 0" class="py-6 text-center text-sm text-(--muted)">
          {{ t("settings.tts.minimax.voicesEmpty") }}
        </p>
        <div
          v-for="voice in minimaxCustomVoices"
          :key="voice.voice_id"
          class="flex flex-wrap items-center justify-between gap-2 border-t border-(--rule) px-4 py-3 first:border-t-0 md:px-5"
        >
          <div class="min-w-0">
            <p class="truncate text-sm">{{ voice.name || voice.voice_id }}</p>
            <p class="truncate font-mono text-xs text-(--muted)">{{ voice.voice_id }}</p>
          </div>
          <div class="flex items-center gap-1">
            <button
              type="button"
              class="stage-icon-btn disabled:pointer-events-none disabled:opacity-40"
              :title="t('settings.tts.minimax.previewVoice')"
              :aria-label="t('settings.tts.minimax.previewVoice')"
              :disabled="!minimaxKeyConfigured || minimaxPreviewing"
              @click="previewMinimaxVoice(voice)"
            >
              <Play :size="15" />
            </button>
            <button
              type="button"
              class="stage-icon-btn hover:bg-red-400/15 hover:text-red-300 disabled:pointer-events-none disabled:opacity-40"
              :title="t('settings.tts.minimax.deleteVoice')"
              :aria-label="t('settings.tts.minimax.deleteVoice')"
              :disabled="!minimaxKeyConfigured || minimaxCloning"
              @click="removeMinimaxVoice(voice)"
            >
              <Trash2 :size="15" />
            </button>
          </div>
        </div>
        <p class="border-t border-(--rule) px-4 py-3 text-xs text-(--muted) md:px-5">
          {{ t("settings.tts.minimax.systemCount", { count: minimaxSystemCount }) }}
        </p>
      </GlassSection>

      <GlassSection
        :title="t('settings.tts.minimax.cloneTitle')"
        :desc="t('settings.tts.minimax.cloneSubtitle')"
      >
        <GlassRow :title="t('settings.tts.minimax.voiceIdLabel')" stack>
          <input
            v-model="minimaxVoiceId"
            class="stage-field"
            maxlength="256"
            :placeholder="t('settings.tts.minimax.voiceIdPlaceholder')"
            :disabled="!minimaxKeyConfigured || minimaxCloning"
          />
        </GlassRow>
        <GlassRow :title="t('settings.tts.minimax.voiceNameLabel')" stack>
          <input
            v-model="minimaxVoiceName"
            class="stage-field"
            maxlength="32"
            :placeholder="t('settings.tts.minimax.voiceNamePlaceholder')"
            :disabled="!minimaxKeyConfigured || minimaxCloning"
          />
        </GlassRow>
        <div class="space-y-3 px-4 py-3.5 md:px-5">
          <div class="flex flex-wrap items-center gap-2">
            <button
              type="button"
              class="stage-btn min-w-0"
              :disabled="!minimaxKeyConfigured || minimaxCloning"
              @click="pickMinimaxSample"
            >
              <FileArchive :size="15" class="shrink-0" />
              <span class="max-w-60 truncate">
                {{
                  minimaxSamplePath
                    ? minimaxSamplePath.split(/[\\/]/).pop()
                    : t("settings.tts.minimax.pickSample")
                }}
              </span>
            </button>
            <button
              type="button"
              class="stage-btn-primary"
              :disabled="!minimaxKeyConfigured || minimaxCloning || !minimaxSamplePath"
              @click="cloneMinimaxVoice"
            >
              <LoaderCircle v-if="minimaxCloning" :size="15" class="animate-spin" />
              <Mic2 v-else :size="15" />
              {{
                minimaxCloning ? t("settings.tts.minimax.cloning") : t("settings.tts.minimax.clone")
              }}
            </button>
          </div>
          <p class="text-xs leading-relaxed text-(--muted)">
            {{ t("settings.tts.minimax.cloneHint") }}
          </p>
        </div>
      </GlassSection>

      <GlassSection
        :title="t('settings.tts.minimax.previewTitle')"
        :desc="t('settings.tts.minimax.previewSubtitle')"
      >
        <div class="px-4 py-3.5 md:px-5">
          <textarea
            v-model="minimaxPreviewText"
            class="stage-field min-h-28 resize-y"
            maxlength="500"
            :placeholder="t('settings.tts.minimax.previewPlaceholder')"
            :disabled="!minimaxKeyConfigured"
          ></textarea>
        </div>
        <GlassRow :title="t('settings.tts.minimax.previewVoiceLabel')">
          <select
            v-model="minimaxPreviewVoice"
            class="stage-field w-56 max-w-full cursor-pointer py-2"
            :disabled="!minimaxKeyConfigured || minimaxVoices.length === 0"
          >
            <option value="">{{ t("settings.tts.minimax.previewSelect") }}</option>
            <option v-for="voice in minimaxVoices" :key="voice.voice_id" :value="voice.voice_id">
              {{ voice.name ? `${voice.name} (${voice.voice_id})` : voice.voice_id }}
            </option>
          </select>
        </GlassRow>
        <div class="flex flex-wrap items-center gap-3 px-4 py-3.5 md:px-5">
          <button
            type="button"
            class="stage-btn-primary"
            :disabled="!minimaxKeyConfigured || !minimaxPreviewVoice || minimaxPreviewing"
            @click="runMinimaxPreview"
          >
            <LoaderCircle v-if="minimaxPreviewing" :size="15" class="animate-spin" />
            <Play v-else :size="15" />
            {{
              minimaxPreviewing
                ? t("settings.tts.minimax.generating")
                : t("settings.tts.minimax.generate")
            }}
          </button>
          <audio ref="minimaxAudioRef" controls class="h-9 min-w-48 flex-1" />
        </div>
      </GlassSection>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type { DialogFilter } from "@tauri-apps/plugin-dialog";
import {
  Check,
  CircleAlert,
  CircleCheck,
  FileArchive,
  FileDown,
  FileJson,
  KeyRound,
  LoaderCircle,
  Mic2,
  Play,
  RefreshCw,
  Trash2,
} from "@lucide/vue";
import { Slider, Toggle } from "@/components/base";
import GlassRow from "@/components/ui/GlassRow.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useUIStore } from "@/stores/modules/ui/ui";
import * as TtsLocal from "@/api/services/tts/tts-local";
import * as TtsCosyvoice from "@/api/services/tts/tts-cosyvoice";
import * as TtsMinimax from "@/api/services/tts/tts-minimax";
import { saveEnvConfigSettings } from "@/api/services/config";
import { speedToLengthScale } from "@/utils/tts/tts-speed";
import { catalogRowState } from "@/utils/tts/tts-download-state";
import type {
  CatalogAsset,
  TtsLocalInstallSnapshot,
  TtsLocalStatus,
  VoiceRecord,
} from "@/api/services/tts/tts-local";

const dialogStore = useDialogStore();
const uiStore = useUIStore();
const { t } = useI18n();
const catalog = ref<readonly CatalogAsset[]>([]);
const status = ref<TtsLocalStatus | null>(null);
const snapshot = ref<TtsLocalInstallSnapshot>({ assets: [], voices: [] });
const loading = ref(false);
// 引擎初始化（加载 DeBERTa ONNX）耗时数秒，期间用黄色"加载中"提示
const engineLoading = ref(false);
const busyAction = ref<string | null>(null);
const importVoiceId = ref("");
const styleVectorsTarget = ref("");
const notice = ref<{ kind: "success" | "error"; text: string } | null>(null);
const previewText = ref("こんにちは、これはローカル音声のテストです。");
const previewVoice = ref("");
const previewSpeed = ref(1);
const previewSdp = ref(0);
const previewing = ref(false);
const audioRef = ref<HTMLAudioElement | null>(null);
let audioUrl: string | null = null;
// cosyvoice 试听独立 audio 元素/URL（与本地 TTS 试听分开，避免同名 ref 互相覆盖）
const cosyAudioRef = ref<HTMLAudioElement | null>(null);
let cosyAudioUrl: string | null = null;
const progressByAsset = ref<Record<string, number>>({});
const downloadError = ref<Record<string, string>>({});
const downloadingId = ref<string | null>(null);
const localTtsEnabled = ref(false);
const savingLocalTts = ref(false);
// CosyVoice 云端语音克隆
const cosyKey = ref("");
const cosyKeyConfigured = ref(false);
const cosyModels = ref<string[]>([]);
const cosyVoices = ref<TtsCosyvoice.CosyVoiceView[]>([]);
const cosyVoiceName = ref("");
const cosyLang = ref("zh");
const cosySamplePath = ref("");
const cosyRegistering = ref(false);
const cosyPreviewVoice = ref("");
const cosyPreviewing = ref(false);
// MiniMax TTS 自定义音色
const minimaxKey = ref("");
const minimaxKeyConfigured = ref(false);
const minimaxReuse = ref(false);
const minimaxApiUrl = ref("");
const minimaxModel = ref("");
const minimaxVoices = ref<TtsMinimax.MinimaxVoiceView[]>([]);
const minimaxVoiceId = ref("");
const minimaxVoiceName = ref("");
const minimaxSamplePath = ref("");
const minimaxCloning = ref(false);
const minimaxSaving = ref(false);
const minimaxPreviewVoice = ref("");
const minimaxPreviewText = ref("");
const minimaxPreviewing = ref(false);
const minimaxAudioRef = ref<HTMLAudioElement | null>(null);
let minimaxAudioUrl: string | null = null;
const minimaxCustomVoices = computed(() =>
  minimaxVoices.value.filter((voice) => voice.kind !== "system"),
);
const minimaxSystemCount = computed(
  () => minimaxVoices.value.filter((voice) => voice.kind === "system").length,
); // 参考音频语言(cosyvoice-v3.5-flash 的 language_hints 官方支持范围)
const COSYVOICE_LANGUAGES = [
  "zh",
  "en",
  "ja",
  "ko",
  "fr",
  "de",
  "ru",
  "pt",
  "th",
  "id",
  "vi",
] as const;
// 云端合成固定使用音色所属模型(注册模型必须与之一致);列表为空时回退官方默认
const DEFAULT_COSYVOICE_MODEL = "cosyvoice-v3.5-flash";

function voiceModelOf(voiceId: string): string {
  const voice = cosyVoices.value.find((v) => v.voice_id === voiceId);
  return voice?.model || cosyModels.value[0] || DEFAULT_COSYVOICE_MODEL;
}
// 审核状态轮询(参考 N.E.K.O.:5s 周期 + 在途/暂停去重 + 失败暂停手动重查)
const statusPolling = new Set<string>();
const statusPaused = new Set<string>();
let statusTimer: ReturnType<typeof setInterval> | null = null;

// 终态(不再轮询)
function isTerminalStatus(status: string | null | undefined): boolean {
  const s = status?.toLowerCase();
  return s === "ok" || s === "undeployed";
}

// 状态徽标样式
function statusClass(status: string | null | undefined): string {
  switch (status?.toLowerCase()) {
    case "ok":
      return "text-(--improved)";
    case "undeployed":
      return "text-red-300";
    case "deploying":
      return "text-(--earned)";
    default:
      return "text-(--muted)";
  }
}

function statusLabel(status: string | null | undefined): string {
  switch (status?.toLowerCase()) {
    case "ok":
      return t("settings.tts.cosyvoice.statusOk");
    case "undeployed":
      return t("settings.tts.cosyvoice.statusUndeployed");
    case "deploying":
      return t("settings.tts.cosyvoice.statusDeploying");
    default:
      return t("settings.tts.cosyvoice.statusUnknown");
  }
}

// 查单个音色状态:终态刷新列表;失败加入暂停集(显示"状态未知"+手动重查)
async function pollVoiceStatus(voiceId: string): Promise<void> {
  statusPolling.add(voiceId);
  try {
    const status = await TtsCosyvoice.voiceStatus(voiceId);
    if (isTerminalStatus(status)) {
      await loadCosyvoice();
    }
    // 非终态:不刷新,下个 5s 周期自动重新加入再查
  } catch {
    statusPaused.add(voiceId);
    await loadCosyvoice();
  } finally {
    statusPolling.delete(voiceId);
  }
}

// 每周期找出需要查的音色:非终态 + 不在途 + 未暂停
function startStatusPolling(): void {
  for (const voice of cosyVoices.value) {
    if (
      isTerminalStatus(voice.status) ||
      statusPolling.has(voice.voice_id) ||
      statusPaused.has(voice.voice_id)
    ) {
      continue;
    }
    void pollVoiceStatus(voice.voice_id);
  }
}

// 手动重查:解除暂停并立即查一次
async function retryVoiceStatus(voiceId: string): Promise<void> {
  statusPaused.delete(voiceId);
  await pollVoiceStatus(voiceId);
}

function stopStatusPolling(): void {
  if (statusTimer) {
    clearInterval(statusTimer);
    statusTimer = null;
  }
}
// 推理设备（本地 TTS 热切换）：Windows / Linux 显示 GPU 选项
const inferenceDevice = ref("cpu");
const savingDevice = ref(false);
const isWindows = /win32|windows/i.test(navigator.userAgent);
// 安卓 WebView 的 UA 也含 "Linux"，需排除（安卓无 GPU 推理后端）
const isLinux = /linux/i.test(navigator.userAgent) && !/android/i.test(navigator.userAgent);
// 可选的特定显卡列表（device:<id> 选项）
const gpuDevices = ref<{ id: number; name: string }[]>([]);
let unlistenProgress: (() => void) | null = null;
let unlistenInstallComplete: UnlistenFn | null = null;
let unlistenDownloadComplete: UnlistenFn | null = null;
let unlistenStatusChanged: UnlistenFn | null = null;
let componentMounted = false;

async function saveInferenceDevice() {
  savingDevice.value = true;
  try {
    await TtsLocal.setDevice(inferenceDevice.value);
    // 提示用型号名而非 device:<id>
    const dev = gpuDevices.value.find((d) => `device:${d.id}` === inferenceDevice.value);
    notice.value = {
      kind: "success",
      text: t("settings.tts.messages.deviceSwitched", {
        name: dev ? dev.name : inferenceDevice.value,
      }),
    };
  } catch (e) {
    console.error("切换推理设备失败:", e);
    notice.value = {
      kind: "error",
      text: t("settings.tts.messages.deviceSwitchFailed", { error: errorText(e) }),
    };
    // 失败时回滚下拉显示
    inferenceDevice.value = "cpu";
  } finally {
    savingDevice.value = false;
  }
}

type FilterIntent = "voice" | "style_vectors";

// Android plugin-dialog interprets the `extensions` field as MIME types
// (not file extensions). ONNX / SBV2 have no registered MIME, so they fall
// back to application/octet-stream; the backend validates the actual file
// via archive::inspect_package and rejects unknown formats.
function dialogFilters(intent: FilterIntent): DialogFilter[] {
  if (/android/i.test(navigator.userAgent)) {
    switch (intent) {
      case "voice":
        return [{ name: "Voice model", extensions: ["application/octet-stream"] }];
      case "style_vectors":
        return [{ name: "style_vectors JSON", extensions: ["application/json", "text/json"] }];
    }
  }
  switch (intent) {
    case "voice":
      return [{ name: "SBV2 voice", extensions: ["sbv2", "onnx"] }];
    case "style_vectors":
      return [{ name: "style_vectors JSON", extensions: ["json"] }];
  }
}

const canPreview = computed(() =>
  Boolean(status.value?.ready && previewVoice.value && previewText.value.trim()),
);

const voicesMissingStyleVectors = computed(() =>
  snapshot.value.voices.filter((voice) => voice.kind === "onnx" && !voice.has_style_vectors),
);

function styleVectorsLabel(voice: VoiceRecord): string {
  if (voice.kind === "sbv2") return t("settings.tts.styleVectors.builtin");
  return voice.has_style_vectors
    ? t("settings.tts.styleVectors.configured")
    : t("settings.tts.styleVectors.missing");
}

function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return JSON.stringify(error);
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const index = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / 1024 ** index).toFixed(index >= 2 ? 1 : 0)} ${units[index]}`;
}

function selectedPath(value: string | string[] | null): string | null {
  if (typeof value === "string") return value;
  return value?.[0] ?? null;
}

function normalizeVoiceId(value: string): string {
  const fileName =
    value
      .split(/[\\/]/)
      .pop()
      ?.replace(/\.(sbv2|onnx)$/i, "") || "local-voice";
  const normalized = fileName
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return (normalized || "local-voice").slice(0, 64);
}

async function refreshAll(): Promise<void> {
  loading.value = true;
  try {
    const [nextCatalog, nextStatus, nextSnapshot] = await Promise.all([
      TtsLocal.listCatalog(),
      TtsLocal.status(),
      TtsLocal.listInstalled(),
    ]);
    catalog.value = nextCatalog;
    status.value = nextStatus;
    snapshot.value = nextSnapshot;
    if (
      !previewVoice.value ||
      !nextSnapshot.voices.some((voice) => voice.voice_id === previewVoice.value)
    ) {
      previewVoice.value = nextSnapshot.voices[0]?.voice_id ?? "";
    }
    await loadCosyvoice();
  } catch (error) {
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.readStatusFailed", { error: errorText(error) })}`,
    };
  } finally {
    loading.value = false;
  }
}

async function pickVoice(): Promise<void> {
  const selection = await open({
    multiple: false,
    filters: dialogFilters("voice"),
  });
  const path = selectedPath(selection);
  if (!path) return;

  busyAction.value = "import:voice";
  notice.value = null;
  try {
    const voiceId = normalizeVoiceId(importVoiceId.value.trim() || path);
    await TtsLocal.importFromPath(path, voiceId);
    importVoiceId.value = "";
    notice.value = {
      kind: "success",
      text: `${t("settings.tts.messages.importVoiceSuccess", { voiceId })}`,
    };
    await refreshAll();
  } catch (error) {
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.importFailed", { error: errorText(error) })}`,
    };
  } finally {
    busyAction.value = null;
  }
}

async function pickStyleVectors(): Promise<void> {
  if (!styleVectorsTarget.value) {
    notice.value = { kind: "error", text: t("settings.tts.messages.styleVectorsNeedSelect") };
    return;
  }
  const selection = await open({
    multiple: false,
    filters: dialogFilters("style_vectors"),
  });
  const path = selectedPath(selection);
  if (!path) return;

  const target = styleVectorsTarget.value;
  busyAction.value = `style-vectors:${target}`;
  notice.value = null;
  try {
    await TtsLocal.importStyleVectors(target, path);
    notice.value = {
      kind: "success",
      text: `${t("settings.tts.messages.styleVectorsSuccess", { target })}`,
    };
    await refreshAll();
  } catch (error) {
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.importFailed", { error: errorText(error) })}`,
    };
  } finally {
    busyAction.value = null;
  }
}

async function removeVoice(voice: VoiceRecord): Promise<void> {
  const confirmed = await dialogStore.confirm(
    `${t("settings.tts.messages.deleteConfirm", { name: voice.display_name || voice.voice_id })}`,
    t("settings.tts.messages.deleteConfirmTitle"),
  );
  if (!confirmed) return;

  busyAction.value = `delete:${voice.voice_id}`;
  notice.value = null;
  try {
    await TtsLocal.deleteVoice(voice.voice_id);
    notice.value = { kind: "success", text: t("settings.tts.messages.deleteSuccess") };
    await refreshAll();
  } catch (error) {
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.deleteFailed", { error: errorText(error) })}`,
    };
  } finally {
    busyAction.value = null;
  }
}

async function removeDeberta(): Promise<void> {
  const confirmed = await dialogStore.confirm(
    t("settings.tts.messages.deleteDebertaConfirm"),
    t("settings.tts.messages.deleteDebertaConfirmTitle"),
  );
  if (!confirmed) return;

  busyAction.value = "delete:deberta";
  notice.value = null;
  try {
    await TtsLocal.deleteDeberta();
    notice.value = { kind: "success", text: t("settings.tts.messages.deleteDebertaSuccess") };
    await refreshAll();
  } catch (error) {
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.deleteDebertaFailed", { error: errorText(error) })}`,
    };
  } finally {
    busyAction.value = null;
  }
}

// Tauri invoke 返回 Vec<u8> 的三种形态:ArrayBuffer(自定义协议 Raw 路径)/
// Uint8Array / number[](postMessage fallback 序列化成 JSON 数组)。
// 统一归一化成 ArrayBuffer 才能正确构造 Blob——直接 Blob([number[]]) 会被
// String() 成逗号字符串,播放必然失败。
function toAudioBuffer(bytes: Uint8Array | ArrayBuffer | number[]): ArrayBuffer {
  if (bytes instanceof ArrayBuffer) return bytes;
  if (ArrayBuffer.isView(bytes)) {
    // TypedArray/DataView 可能是更大 ArrayBuffer 的部分视图(byteOffset/byteLength 限定),
    // 直接返回 bytes.buffer 会带上视图外的无关字节,必须切出精确区间。
    // Tauri invoke 返回的底层 buffer 实际一定是 ArrayBuffer(非 SharedArrayBuffer),断言安全
    return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
  }
  return new Uint8Array(bytes).buffer;
}

async function runPreview(): Promise<void> {
  if (!canPreview.value) return;
  previewing.value = true;
  notice.value = null;
  try {
    const bytes = await TtsLocal.synthesizePreview({
      text: previewText.value.trim(),
      voiceId: previewVoice.value,
      lengthScale: speedToLengthScale(previewSpeed.value),
      sdpRatio: previewSdp.value,
    });
    if (audioUrl) URL.revokeObjectURL(audioUrl);
    audioUrl = URL.createObjectURL(new Blob([toAudioBuffer(bytes)], { type: "audio/wav" }));
    await nextTick();
    if (audioRef.value) {
      audioRef.value.src = audioUrl;
      await audioRef.value.play();
    }
  } catch (error) {
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.previewFailed", { error: errorText(error) })}`,
    };
  } finally {
    previewing.value = false;
  }
}

async function loadLocalTtsSwitch(): Promise<void> {
  try {
    const switchStatus = await TtsLocal.getEnabled();
    localTtsEnabled.value = switchStatus.effective_enabled;
  } catch (error) {
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.readSwitchFailed", { error: errorText(error) })}`,
    };
  }
}

async function saveLocalTtsSwitch(enabled: boolean): Promise<void> {
  localTtsEnabled.value = enabled;
  savingLocalTts.value = true;
  try {
    // 开启时后端会同步 init 引擎（加载 DeBERTa 需数秒），期间显示"加载中"
    if (localTtsEnabled.value) engineLoading.value = true;
    const switchStatus = await TtsLocal.setEnabled(localTtsEnabled.value);
    localTtsEnabled.value = switchStatus.effective_enabled;
    // 开关命令会同步初始化/卸载引擎，刷新 status 让 ready 反映真实状态，
    // 否则试听区域会一直停留在旧的"未就绪"禁用态。
    await refreshAll();
    if (localTtsEnabled.value) {
      // 开启成功：左上角弹窗引导去角色语音设置切换 TTS 类型
      uiStore.showNotification({
        type: "info",
        title: t("settings.tts.messages.enableHintTitle"),
        message: t("settings.tts.messages.enableHintMessage"),
        duration: 6000,
        skipTipsCheck: true,
      });
    }
    notice.value = {
      kind: "success",
      text: localTtsEnabled.value
        ? status.value?.ready
          ? t("settings.tts.messages.switchEnabled")
          : t("settings.tts.messages.switchEnabledNotReady")
        : t("settings.tts.messages.switchDisabled"),
    };
  } catch (error) {
    localTtsEnabled.value = !localTtsEnabled.value;
    notice.value = {
      kind: "error",
      text: `${t("settings.tts.messages.saveSwitchFailed", { error: errorText(error) })}`,
    };
  } finally {
    engineLoading.value = false;
    savingLocalTts.value = false;
  }
}

function rowState(assetId: string) {
  const asset = catalog.value.find((item) => item.id === assetId);
  if (!asset) return "missing";
  return catalogRowState({
    asset,
    progressPercent: progressByAsset.value[assetId],
    errorMessage: downloadError.value[assetId],
    status: status.value,
    voices: snapshot.value.voices,
  });
}

function rowLabel(assetId: string): string {
  const state = rowState(assetId);
  if (state === "installed") return t("settings.tts.download.installed");
  if (state === "downloading") return t("settings.tts.download.downloading");
  if (state === "error") return t("settings.tts.download.retry");
  return t("settings.tts.download.start");
}

watch(
  () => snapshot.value.voices,
  (voices) => {
    if (!voices.some((voice) => voice.voice_id === previewVoice.value)) {
      previewVoice.value = voices[0]?.voice_id ?? "";
    }
    if (
      styleVectorsTarget.value &&
      !voices.some((voice) => voice.voice_id === styleVectorsTarget.value)
    ) {
      styleVectorsTarget.value = "";
    }
  },
);

onMounted(async () => {
  componentMounted = true;
  const [installComplete, downloadComplete, statusChanged] = await Promise.all([
    listen("tts://install-complete", () => {
      void refreshAll();
    }),
    listen("tts://download-complete", () => {
      void refreshAll();
    }),
    // 历史页「生成语音」触发：生成前后端会广播，静默刷新引擎就绪状态
    listen("tts://status-changed", () => {
      void refreshAll();
    }),
  ]);
  if (!componentMounted) {
    installComplete();
    downloadComplete();
    statusChanged();
    return;
  }
  unlistenInstallComplete = installComplete;
  unlistenDownloadComplete = downloadComplete;
  unlistenStatusChanged = statusChanged;

  await loadLocalTtsSwitch();
  await refreshAll();
  await loadCosyvoice();
  await loadMinimax();
  // 审核状态轮询(每 5s;终态自动停止,失败自动暂停)
  statusTimer = setInterval(startStatusPolling, 5000);
  startStatusPolling();

  // 加载 GPU 设备列表（Windows 用 DXGI，Linux 用 Vulkan 枚举特定显卡）
  if (isWindows || isLinux) {
    try {
      const devices = await TtsLocal.listDevices();
      gpuDevices.value = devices.map((d) => ({ id: d.id, name: d.name }));
    } catch (e) {
      console.error("枚举推理设备失败:", e);
    }
  }

  // 读取当前推理设备（持久化配置），同步下拉框显示
  try {
    const current = await TtsLocal.getDevice();
    if (current) inferenceDevice.value = current;
  } catch (e) {
    console.error("读取推理设备失败:", e);
  }
  if (!componentMounted) return;
  unlistenProgress = TtsLocal.onDownloadProgress((progress) => {
    progressByAsset.value = {
      ...progressByAsset.value,
      [progress.asset_id]: progress.percent,
    };
  });
});

onUnmounted(() => {
  componentMounted = false;
  stopStatusPolling();
  if (audioUrl) URL.revokeObjectURL(audioUrl);
  if (cosyAudioUrl) URL.revokeObjectURL(cosyAudioUrl);
  if (minimaxAudioUrl) URL.revokeObjectURL(minimaxAudioUrl);
  unlistenProgress?.();
  unlistenProgress = null;
  unlistenInstallComplete?.();
  unlistenInstallComplete = null;
  unlistenDownloadComplete?.();
  unlistenDownloadComplete = null;
  unlistenStatusChanged?.();
  unlistenStatusChanged = null;
});

async function loadCosyvoice(): Promise<void> {
  try {
    const cfg = await TtsCosyvoice.getConfig();
    cosyKeyConfigured.value = cfg.api_key_configured;
    cosyModels.value = cfg.models;
    const voices = await TtsCosyvoice.listVoices();
    cosyVoices.value = voices;
    if (!cosyPreviewVoice.value || !voices.some((v) => v.voice_id === cosyPreviewVoice.value)) {
      cosyPreviewVoice.value = voices[0]?.voice_id ?? "";
    }
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.cosyvoice.notices.loadConfigFailed", { error: errorText(e) }),
    };
  }
}

async function saveCosyKey(): Promise<void> {
  const key = cosyKey.value.trim();
  if (!key) return;
  try {
    await TtsCosyvoice.saveApiKey(key);
    cosyKey.value = "";
    cosyKeyConfigured.value = true;
    notice.value = { kind: "success", text: t("settings.tts.cosyvoice.notices.keySaved") };
    await loadCosyvoice();
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.cosyvoice.notices.keySaveFailed", { error: errorText(e) }),
    };
  }
}

async function pickCosySample(): Promise<void> {
  // Android 上 plugin-dialog 的 extensions 字段是 MIME 类型(非扩展名),需特判
  const filters = /android/i.test(navigator.userAgent)
    ? [{ name: "Audio sample", extensions: ["audio/wav", "audio/mpeg", "audio/flac"] }]
    : [{ name: "Audio sample", extensions: ["wav", "mp3", "flac"] }];
  const selection = await open({ multiple: false, filters });
  const path = selectedPath(selection);
  if (path) cosySamplePath.value = path;
}

async function registerCosyVoice(): Promise<void> {
  const name = cosyVoiceName.value.trim();
  if (!name || !cosySamplePath.value) {
    notice.value = { kind: "error", text: t("settings.tts.cosyvoice.notices.needNameAndSample") };
    return;
  }
  cosyRegistering.value = true;
  notice.value = null;
  try {
    const record = await TtsCosyvoice.createVoice(
      name,
      cosyModels.value[0] || DEFAULT_COSYVOICE_MODEL,
      cosySamplePath.value,
      cosyLang.value,
      (phase) => {
        // 后端 progress 传 phase key（uploading/submitting/submitted），此处映射本地化文案
        const phaseText = t(`settings.tts.cosyvoice.phases.${phase}`);
        notice.value = { kind: "success", text: phaseText };
      },
    );
    notice.value = {
      kind: "success",
      text: t("settings.tts.cosyvoice.notices.voiceSubmitted", {
        name: record.name,
        voiceId: record.voice_id,
      }),
    };
    cosyVoiceName.value = "";
    cosySamplePath.value = "";
    await loadCosyvoice();
    startStatusPolling();
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.cosyvoice.notices.registerFailed", { error: errorText(e) }),
    };
  } finally {
    cosyRegistering.value = false;
  }
}

async function removeCosyVoice(voice: TtsCosyvoice.CosyVoiceView): Promise<void> {
  const confirmed = await dialogStore.confirm(
    t("settings.tts.cosyvoice.notices.deleteConfirm", { name: voice.name }),
    t("settings.tts.cosyvoice.notices.deleteTitle"),
  );
  if (!confirmed) return;
  try {
    await TtsCosyvoice.deleteVoice(voice.voice_id);
    await loadCosyvoice();
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.cosyvoice.notices.deleteFailed", { error: errorText(e) }),
    };
  }
}

// 音色卡片的试听:合成模型取音色自己所属的模型(必须与注册模型一致,否则云端报错)
async function previewVoiceFrom(voice: TtsCosyvoice.CosyVoiceView): Promise<void> {
  cosyPreviewVoice.value = voice.voice_id;
  await runCosyPreview();
}

async function runCosyPreview(): Promise<void> {
  if (!cosyPreviewVoice.value) return;
  if (!previewText.value.trim()) {
    notice.value = { kind: "error", text: t("settings.tts.cosyvoice.notices.needPreviewText") };
    return;
  }
  cosyPreviewing.value = true;
  notice.value = null;
  try {
    const bytes = await TtsCosyvoice.synthesizePreview(
      voiceModelOf(cosyPreviewVoice.value),
      cosyPreviewVoice.value,
      previewText.value.trim(),
    );
    if (cosyAudioUrl) URL.revokeObjectURL(cosyAudioUrl);
    cosyAudioUrl = URL.createObjectURL(new Blob([toAudioBuffer(bytes)], { type: "audio/wav" }));
    await nextTick();
    if (cosyAudioRef.value) {
      cosyAudioRef.value.src = cosyAudioUrl;
      await cosyAudioRef.value.play();
    }
  } catch (e) {
    console.error("[cosyvoice] 试听失败", e);
    notice.value = {
      kind: "error",
      text: t("settings.tts.cosyvoice.notices.previewFailed", { error: errorText(e) }),
    };
  } finally {
    cosyPreviewing.value = false;
  }
}

// ---- MiniMax TTS 自定义音色 ----
async function loadMinimax(): Promise<void> {
  try {
    const cfg = await TtsMinimax.getConfig();
    minimaxKeyConfigured.value = cfg.api_key_configured;
    minimaxReuse.value = cfg.reuse_llm;
    minimaxApiUrl.value = cfg.api_url;
    minimaxModel.value = cfg.model;
    if (!cfg.api_key_configured) {
      minimaxVoices.value = [];
      return;
    }
    const voices = await TtsMinimax.listVoices();
    minimaxVoices.value = voices;
    if (!voices.some((voice) => voice.voice_id === minimaxPreviewVoice.value)) {
      minimaxPreviewVoice.value = voices[0]?.voice_id ?? "";
    }
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.minimax.notices.loadFailed", { error: errorText(e) }),
    };
  }
}

// 复用开关与密钥走通用设置命令，写入后回读真实状态
async function saveMinimaxSettings(
  values: Record<string, string>,
  successKey: string,
): Promise<boolean> {
  minimaxSaving.value = true;
  try {
    await saveEnvConfigSettings(values);
    notice.value = { kind: "success", text: t(successKey) };
    await loadMinimax();
    return true;
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.minimax.notices.saveFailed", { error: errorText(e) }),
    };
    await loadMinimax();
    return false;
  } finally {
    minimaxSaving.value = false;
  }
}

async function saveMinimaxReuse(checked: boolean): Promise<void> {
  await saveMinimaxSettings(
    { "tts.minimax_tts_reuse_llm": checked ? "true" : "false" },
    "settings.tts.minimax.notices.reuseSaved",
  );
}

async function saveMinimaxKey(): Promise<void> {
  const key = minimaxKey.value.trim();
  if (!key) return;
  const saved = await saveMinimaxSettings(
    { "tts.minimax_tts_api_key": key },
    "settings.tts.minimax.notices.keySaved",
  );
  if (saved) minimaxKey.value = "";
}

async function pickMinimaxSample(): Promise<void> {
  // Android 上 plugin-dialog 的 extensions 字段是 MIME 类型(非扩展名),需特判
  const filters = /android/i.test(navigator.userAgent)
    ? [{ name: "Audio sample", extensions: ["audio/wav", "audio/mpeg", "audio/mp4"] }]
    : [{ name: "Audio sample", extensions: ["wav", "mp3", "m4a"] }];
  const selection = await open({ multiple: false, filters });
  const path = selectedPath(selection);
  if (path) minimaxSamplePath.value = path;
}

async function cloneMinimaxVoice(): Promise<void> {
  const voiceId = minimaxVoiceId.value.trim();
  if (!voiceId || !minimaxSamplePath.value) {
    notice.value = { kind: "error", text: t("settings.tts.minimax.notices.needIdAndSample") };
    return;
  }
  minimaxCloning.value = true;
  notice.value = null;
  try {
    const record = await TtsMinimax.cloneVoice(
      voiceId,
      minimaxVoiceName.value.trim(),
      minimaxSamplePath.value,
      "",
      (phase) => {
        notice.value = { kind: "success", text: t(`settings.tts.minimax.phases.${phase}`) };
      },
    );
    notice.value = {
      kind: "success",
      text: t("settings.tts.minimax.notices.cloned", { voiceId: record.voice_id }),
    };
    minimaxVoiceId.value = "";
    minimaxVoiceName.value = "";
    minimaxSamplePath.value = "";
    await loadMinimax();
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.minimax.notices.cloneFailed", { error: errorText(e) }),
    };
  } finally {
    minimaxCloning.value = false;
  }
}

async function removeMinimaxVoice(voice: TtsMinimax.MinimaxVoiceView): Promise<void> {
  const confirmed = await dialogStore.confirm(
    t("settings.tts.minimax.notices.deleteConfirm", { name: voice.name || voice.voice_id }),
    t("settings.tts.minimax.notices.deleteTitle"),
  );
  if (!confirmed) return;
  try {
    await TtsMinimax.deleteVoice(voice.voice_id, voice.kind);
    await loadMinimax();
  } catch (e) {
    notice.value = {
      kind: "error",
      text: t("settings.tts.minimax.notices.deleteFailed", { error: errorText(e) }),
    };
  }
}

async function previewMinimaxVoice(voice: TtsMinimax.MinimaxVoiceView): Promise<void> {
  minimaxPreviewVoice.value = voice.voice_id;
  await runMinimaxPreview();
}

async function runMinimaxPreview(): Promise<void> {
  if (!minimaxPreviewVoice.value) return;
  const text = minimaxPreviewText.value.trim();
  if (!text) {
    notice.value = { kind: "error", text: t("settings.tts.minimax.notices.needPreviewText") };
    return;
  }
  minimaxPreviewing.value = true;
  notice.value = null;
  try {
    const bytes = await TtsMinimax.synthesizePreview(minimaxPreviewVoice.value, text);
    if (minimaxAudioUrl) URL.revokeObjectURL(minimaxAudioUrl);
    minimaxAudioUrl = URL.createObjectURL(new Blob([toAudioBuffer(bytes)], { type: "audio/wav" }));
    await nextTick();
    if (minimaxAudioRef.value) {
      minimaxAudioRef.value.src = minimaxAudioUrl;
      await minimaxAudioRef.value.play();
    }
  } catch (e) {
    console.error("[minimax] 试听失败", e);
    notice.value = {
      kind: "error",
      text: t("settings.tts.minimax.notices.previewFailed", { error: errorText(e) }),
    };
  } finally {
    minimaxPreviewing.value = false;
  }
}

async function triggerDownload(assetId: string): Promise<void> {
  if (downloadingId.value) return;
  downloadingId.value = assetId;
  const nextProgress = { ...progressByAsset.value };
  delete nextProgress[assetId];
  progressByAsset.value = nextProgress;
  const nextErrors = { ...downloadError.value };
  delete nextErrors[assetId];
  downloadError.value = nextErrors;
  try {
    await TtsLocal.download(assetId);
    await refreshAll();
    const completedProgress = { ...progressByAsset.value };
    completedProgress[assetId] = 100;
    progressByAsset.value = completedProgress;
  } catch (error) {
    downloadError.value = {
      ...downloadError.value,
      [assetId]: errorText(error),
    };
  } finally {
    downloadingId.value = null;
  }
}
</script>
