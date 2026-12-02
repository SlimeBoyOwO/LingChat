<template>
  <MenuPage>
    <MenuItem :title="t('settings.sherpa.title')" size="large">
      <template #header>
        <Cpu :size="20" class="text-violet-300" />
      </template>

      <div class="flex min-h-0 flex-col gap-6">
        <!-- 模型列表 -->
        <section class="config-section">
          <h4 class="section-title">
            <Package :size="16" />
            {{ t("settings.sherpa.models") }}
          </h4>
          <div class="model-list">
            <div
              v-for="model in availableModels"
              :key="model.id"
              class="model-item"
              :class="{ selected: selectedModelId === model.id }"
              @click="selectModel(model)"
            >
              <div class="model-info">
                <span class="model-name">{{ model.display_name }}</span>
                <span class="model-meta">
                  <span v-if="isAsrModel(model)" class="tag-asr">{{
                    t("settings.sherpa.asrTag")
                  }}</span>
                  {{ model.model_type.toUpperCase() }} · {{ model.language }} ·
                  {{ formatSize(model.size_bytes) }}
                </span>
              </div>
              <div class="model-actions">
                <button
                  v-if="!model.installed"
                  class="btn-icon btn-download"
                  :disabled="isDownloading(model.id)"
                  @click.stop="downloadModel(model.id)"
                >
                  <Loader2 v-if="isDownloading(model.id)" :size="14" class="spin" />
                  <Download v-else :size="14" />
                </button>
                <button
                  v-else
                  class="btn-icon btn-delete"
                  :disabled="deleting === model.id || isDownloading(model.id)"
                  @click.stop="deleteModel(model.id)"
                >
                  <Loader2 v-if="deleting === model.id" :size="14" class="spin" />
                  <Trash2 v-else :size="14" />
                </button>
              </div>
              <div v-if="isDownloading(model.id)" class="model-progress">
                <div class="progress-track">
                  <div
                    class="progress-fill"
                    :style="{ width: Math.round(progressByModel[model.id] ?? 0) + '%' }"
                  />
                </div>
                <span class="progress-text">{{ Math.round(progressByModel[model.id] ?? 0) }}%</span>
              </div>
            </div>
            <p v-if="availableModels.length === 0" class="no-models">
              {{ t("settings.sherpa.noModels") }}
            </p>
          </div>
          <button class="btn-secondary btn-block" @click="openModelManager">
            <FolderOpen :size="16" /> {{ t("settings.sherpa.manageModels") }}
          </button>
        </section>

        <!-- 模型配置 -->
        <section class="config-section">
          <h4 class="section-title">
            <Settings :size="16" />
            {{ t("settings.sherpa.modelConfig") }}
          </h4>
          <div class="config-grid">
            <div class="config-item">
              <label class="config-label">{{ t("settings.sherpa.modelType") }}</label>
              <select v-model="config.model_type" class="config-select">
                <option value="vits">VITS</option>
                <option value="fastspeech2">FastSpeech2</option>
                <option value="matcha">Matcha-TTS</option>
                <option value="kokoro">Kokoro</option>
                <option value="kitten">Kitten</option>
                <option value="zipvoice">ZipVoice</option>
                <option value="pocket">Pocket TTS</option>
                <option value="supertonic">Supertonic</option>
              </select>
            </div>
            <div class="config-item">
              <label class="config-label">{{ t("settings.sherpa.language") }}</label>
              <select v-model="config.lang" class="config-select">
                <option value="zh">中文</option>
                <option value="en">English</option>
                <option value="ja">日本語</option>
                <option value="ko">한국어</option>
              </select>
            </div>
            <div v-if="!isCloneModel" class="config-item">
              <label class="config-label">
                {{ t("settings.sherpa.voice") }}
                <span v-if="speakersLoading" class="voice-count">
                  {{ t("settings.sherpa.voiceLoading") }}
                </span>
                <span v-else-if="speakers" class="voice-count">
                  {{ t("settings.sherpa.voiceCount", { n: speakers.num_speakers }) }}
                </span>
              </label>
              <select v-model="config.voice" class="config-select">
                <option value="female">
                  {{ t("settings.characterInfo.fields.sherpaOnnxVoicesFemale") }}
                </option>
                <option value="male">
                  {{ t("settings.characterInfo.fields.sherpaOnnxVoicesMale") }}
                </option>
                <option value="child">
                  {{ t("settings.characterInfo.fields.sherpaOnnxVoicesChild") }}
                </option>
                <option value="elderly">
                  {{ t("settings.characterInfo.fields.sherpaOnnxVoicesElderly") }}
                </option>
                <option v-if="voiceNotInList" :value="config.voice">
                  {{ config.voice }}
                </option>
                <optgroup
                  v-if="speakers && speakers.speakers.length > 0"
                  :label="t('settings.sherpa.voiceAll')"
                >
                  <option
                    v-for="speaker in speakers.speakers"
                    :key="speaker.sid"
                    :value="String(speaker.sid)"
                  >
                    {{ speakerLabel(speaker) }}
                  </option>
                </optgroup>
              </select>
            </div>
            <div v-else class="config-item">
              <label class="config-label">{{ t("settings.sherpa.voice") }}</label>
              <p class="config-note">{{ t("settings.sherpa.voiceFromReference") }}</p>
            </div>
          </div>
        </section>

        <!-- 零样本声音克隆 -->
        <section v-if="isCloneModel" class="config-section zero-shot-section">
          <h4 class="section-title">
            <Wand2 :size="16" />
            {{ t("settings.sherpa.zeroShot") }}
          </h4>
          <p class="section-desc">{{ t("settings.sherpa.zeroShotDesc") }}</p>

          <div class="ref-audio-card" :class="{ active: config.ref_audio_path }">
            <div class="ref-audio-info">
              <Mic :size="24" class="ref-audio-icon" />
              <div v-if="config.ref_audio_path" class="ref-audio-detail">
                <span class="ref-audio-name">{{ refAudioName }}</span>
                <span class="ref-audio-status">{{ t("settings.sherpa.refLoaded") }}</span>
              </div>
              <div v-else class="ref-audio-detail">
                <span class="ref-audio-name">{{ t("settings.sherpa.refNone") }}</span>
                <span class="ref-audio-status">{{ t("settings.sherpa.refImportHint") }}</span>
              </div>
            </div>
            <div class="ref-audio-actions">
              <!-- 试听已导入的参考音频（导入时已转 WAV） -->
              <button
                v-if="config.ref_audio_path"
                class="btn-secondary"
                @click="toggleRefAudioPreview"
              >
                <Square v-if="refAudioPlaying" :size="16" />
                <Play v-else :size="16" />
                {{
                  refAudioPlaying ? t("settings.sherpa.refStop") : t("settings.sherpa.refListen")
                }}
              </button>
              <button class="btn-secondary" :disabled="importingRefAudio" @click="pickRefAudio">
                <FolderOpen :size="16" />
                {{
                  importingRefAudio
                    ? t("settings.sherpa.refImporting")
                    : config.ref_audio_path
                      ? t("settings.sherpa.refChange")
                      : t("settings.sherpa.refPick")
                }}
              </button>
              <button
                v-if="config.ref_audio_path"
                class="btn-secondary btn-danger"
                @click="clearRefAudio"
              >
                <X :size="16" /> {{ t("settings.sherpa.refClear") }}
              </button>
            </div>
          </div>

          <div v-if="config.ref_audio_path" class="ref-text-group">
            <div class="ref-text-header">
              <label class="config-label">{{ t("settings.sherpa.refText") }}</label>
              <button
                class="ref-transcribe-btn"
                :disabled="refTranscribing"
                @click="transcribeRefAudio"
              >
                {{
                  refTranscribing
                    ? t("settings.sherpa.refTranscribing")
                    : t("settings.sherpa.refTranscribe")
                }}
              </button>
            </div>
            <input
              v-model="config.ref_text"
              type="text"
              class="config-input"
              :placeholder="t('settings.sherpa.refTextPlaceholder')"
            />
            <p class="param-hint">{{ t("settings.sherpa.refTextHint") }}</p>
          </div>
        </section>

        <!-- 高级设置：采样参数 + 推理线程 -->
        <section class="config-section">
          <button class="advanced-toggle" type="button" @click="advancedOpen = !advancedOpen">
            <span class="section-title">
              <SlidersHorizontal :size="16" />
              {{ t("settings.sherpa.advanced") }}
            </span>
            <ChevronDown :size="16" class="advanced-chevron" :class="{ open: advancedOpen }" />
          </button>

          <div v-if="advancedOpen" class="advanced-body">
            <div class="param-grid">
              <div class="param-item">
                <div class="param-header">
                  <label class="param-label">{{ t("settings.sherpa.speed") }}</label>
                  <span class="param-value">{{ config.speed.toFixed(1) }}</span>
                </div>
                <input
                  v-model.number="config.speed"
                  type="range"
                  min="0.5"
                  max="2.0"
                  step="0.1"
                  class="param-slider"
                />
              </div>
              <div class="param-item">
                <div class="param-header">
                  <label class="param-label">{{ t("settings.sherpa.numSteps") }}</label>
                  <span class="param-value">{{ config.num_steps }}</span>
                </div>
                <input
                  v-model.number="config.num_steps"
                  type="range"
                  min="1"
                  max="10"
                  step="1"
                  class="param-slider"
                />
              </div>
              <div class="param-item">
                <div class="param-header">
                  <label class="param-label">{{ t("settings.sherpa.guidanceScale") }}</label>
                  <span class="param-value">{{ config.guidance_scale.toFixed(1) }}</span>
                </div>
                <input
                  v-model.number="config.guidance_scale"
                  type="range"
                  min="1"
                  max="10"
                  step="0.1"
                  class="param-slider"
                />
              </div>
              <div class="param-item">
                <div class="param-header">
                  <label class="param-label">{{ t("settings.sherpa.numThreads") }}</label>
                  <span class="param-value">
                    {{
                      config.num_threads === 0
                        ? t("settings.sherpa.numThreadsAuto")
                        : t("settings.sherpa.numThreadsValue", { n: config.num_threads })
                    }}
                  </span>
                </div>
                <input
                  v-model.number="config.num_threads"
                  type="range"
                  min="0"
                  :max="maxThreads"
                  step="1"
                  class="param-slider"
                  :disabled="savingThreads"
                  @change="saveNumThreads"
                />
              </div>
            </div>
            <p class="param-hint">{{ t("settings.sherpa.tuningHint") }}</p>
            <p class="param-hint">{{ t("settings.sherpa.numThreadsHint") }}</p>
          </div>
        </section>

        <!-- 试听测试 -->
        <section class="config-section test-section">
          <h4 class="section-title">
            <Play :size="16" />
            {{ t("settings.sherpa.test") }}
          </h4>
          <div class="test-row">
            <input
              v-model="testText"
              type="text"
              class="config-input test-input"
              :placeholder="t('settings.sherpa.testPlaceholder')"
            />
            <button
              class="btn-primary"
              :disabled="testing || playlist !== null || !selectedModelId"
              @click="testVoice"
            >
              <Loader2 v-if="testing" :size="16" class="spin" />
              <Play v-else :size="16" />
              {{ testing ? t("settings.sherpa.synthesizing") : t("settings.sherpa.listen") }}
            </button>
            <button
              v-if="playlist !== null"
              class="btn-secondary"
              :title="t('settings.sherpa.stopPlayback')"
              @click="stopPreview"
            >
              <Square :size="16" />
            </button>
          </div>
          <p v-if="!selectedModelId" class="test-hint">{{ t("settings.sherpa.noModelHint") }}</p>
        </section>
      </div>
    </MenuItem>
  </MenuPage>
</template>

<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from "vue";
import { useI18n } from "vue-i18n";
import {
  Cpu,
  Package,
  Settings,
  SlidersHorizontal,
  Wand2,
  Mic,
  Play,
  Square,
  FolderOpen,
  Download,
  Trash2,
  Loader2,
  X,
  ChevronDown,
} from "@lucide/vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { isPermissionGranted, requestPermission } from "@tauri-apps/plugin-notification";
import { MenuItem, MenuPage } from "../../ui";
import {
  listSherpaModels,
  listSherpaSpeakers,
  downloadSherpaModel,
  deleteSherpaModel,
  importSherpaRefAudio,
  transcribeSherpaRefAudio,
  getSherpaNumThreads,
  setSherpaNumThreads,
  onSherpaDownloadProgress,
  type SherpaOnnxModelRecord,
  type SherpaSpeakersInfo,
} from "@/api/services/tts/tts-local";
import { playLocalAudio, stopCurrentAudio } from "@/utils/mediaUrl";
import { decodePathFileName } from "@/utils/path";
import { audioDialogFilters } from "@/utils/dialogFilters";
import { isAndroid } from "@/utils/platform";
import { useUIStore } from "@/stores/modules/ui/ui";

const { t } = useI18n();

const uiStore = useUIStore();

const availableModels = ref<SherpaOnnxModelRecord[]>([]);
const selectedModelId = ref("");
const downloading = ref<Record<string, boolean>>({});
const deleting = ref<string | null>(null);
const progressByModel = ref<Record<string, number>>({});

/** 每个模型独立记录下载状态，允许多个模型同时下载。 */
function isDownloading(modelId: string): boolean {
  return downloading.value[modelId] === true;
}

function setDownloading(modelId: string, active: boolean) {
  const next = { ...downloading.value };
  if (active) {
    next[modelId] = true;
  } else {
    delete next[modelId];
  }
  downloading.value = next;
}
const testing = ref(false);
/** 当前模型自带的音色列表（读 ONNX metadata，不加载模型）。 */
const speakers = ref<SherpaSpeakersInfo | null>(null);
const speakersLoading = ref(false);
/** 并发切模型时只认最后一次请求的结果。 */
let speakersRequest = 0;
const importingRefAudio = ref(false);
const refTranscribing = ref(false);
/** 只接受最后一次识别结果，避免切换音频后旧结果覆盖新文本。 */
let refTranscribeSequence = 0;
const refAudioPlaying = ref(false);
const playlist = ref<HTMLAudioElement | null>(null);
const testText = ref("你好，这是一段测试语音。");

let progressUnlisten: (() => void) | null = null;

const config = ref({
  model_type: "vits",
  lang: "zh",
  voice: "female",
  speed: 1.0,
  // 步数/引导强度默认值需与后端 SherpaTuning::default() 一致，仅 flow-matching 模型使用。
  num_steps: 4,
  guidance_scale: 1.0,
  // 推理线程数；0 = 自动。后端会按 CPU 核数收敛，这里只用核数决定滑块上限。
  num_threads: 0,
  ref_audio_path: "",
  ref_text: "",
});

/** 高级设置默认收起，避免把试听流程挤下去。 */
const advancedOpen = ref(false);
const savingThreads = ref(false);

/** 参考音频克隆模型：音色由参考音频决定，sid 与音色下拉都不生效。 */
const CLONE_MODEL_TYPES = ["zipvoice", "pocket"];
const isCloneModel = computed(() => CLONE_MODEL_TYPES.includes(config.value.model_type));

/** 滑块上限：取逻辑核数（最高 16，与后端 NUM_THREADS_MAX 对齐）。 */
const maxThreads = computed(() => Math.max(1, Math.min(navigator.hardwareConcurrency || 4, 16)));

const refAudioName = computed(() => {
  // content:// URI 末段是 percent-encoded 文档 id，需解码后取文件名。
  return decodePathFileName(config.value.ref_audio_path);
});

onMounted(() => {
  loadModels();
  void loadNumThreads();
  progressUnlisten = onSherpaDownloadProgress((progress) => {
    progressByModel.value = {
      ...progressByModel.value,
      [progress.asset_id]: progress.percent,
    };
  });
});

onUnmounted(() => {
  progressUnlisten?.();
  progressUnlisten = null;
  stopRefAudioPreview();
});

async function loadModels() {
  try {
    availableModels.value = await listSherpaModels();
  } catch (error) {
    console.error("加载模型列表失败:", error);
    availableModels.value = [];
  }
}

/** 读取持久化的推理线程数（0 = 自动）。 */
async function loadNumThreads() {
  try {
    const threads = await getSherpaNumThreads();
    // 换到核数更少的设备时，滑块上限变小；显示值也要跟着收敛。
    config.value.num_threads = Math.min(threads, maxThreads.value);
  } catch (error) {
    console.error("读取推理线程设置失败:", error);
  }
}

/** 滑块松开时保存；失败则回读后端值，避免界面与运行时不一致。 */
async function saveNumThreads() {
  const threads = config.value.num_threads;
  savingThreads.value = true;
  try {
    await setSherpaNumThreads(threads);
  } catch (error: any) {
    console.error("保存推理线程设置失败:", error);
    uiStore.showError({
      title: t("settings.sherpa.numThreadsSaveFailed"),
      message: typeof error === "string" ? error : error?.message || String(error),
    });
    await loadNumThreads();
  } finally {
    savingThreads.value = false;
  }
}

/** ASR 识别模型不参与 TTS 合成。 */
function isAsrModel(model: SherpaOnnxModelRecord) {
  return model.model_type.startsWith("asr");
}

function selectModel(model: SherpaOnnxModelRecord) {
  if (isAsrModel(model)) return;
  // 未安装的模型需先下载。
  if (!model.installed) return;
  selectedModelId.value = model.id;
  config.value.model_type = model.model_type;
  config.value.lang = model.language;
  config.value.voice = model.voice;
  void loadSpeakers(model.id);
}

/** 异步读取模型音色（读 metadata）；失败时退回语义档。 */
async function loadSpeakers(modelId: string) {
  // 克隆模型没有 speaker 列表，音色由参考音频决定。
  if (isCloneModel.value) {
    speakersRequest++;
    speakers.value = null;
    speakersLoading.value = false;
    return;
  }
  const request = ++speakersRequest;
  speakersLoading.value = true;
  // 旧模型的 sid 列表不再有效，先清空。
  speakers.value = null;
  try {
    const info = await listSherpaSpeakers(modelId);
    if (request === speakersRequest) speakers.value = info;
  } catch (error) {
    console.warn("读取模型音色失败:", error);
    if (request === speakersRequest) speakers.value = null;
  } finally {
    if (request === speakersRequest) speakersLoading.value = false;
  }
}

/** 四个语义档；kokoro 按语言自动挑选。 */
const VOICE_PRESETS = ["female", "male", "child", "elderly"] as const;

/** 当前值不在选项里时补一项，避免下拉框空白。 */
const voiceNotInList = computed(() => {
  const value = config.value.voice;
  if (!value || (VOICE_PRESETS as readonly string[]).includes(value)) return false;
  return !speakers.value?.speakers.some((speaker) => String(speaker.sid) === value);
});

function speakerLabel(speaker: { sid: number; name: string }): string {
  return speaker.name ? `${speaker.sid} · ${speaker.name}` : String(speaker.sid);
}

/**
 * Android 13+ 需要通知权限才能显示下载保活通知。
 * 未授权时前台服务仍能保活，所以这里只是尽力申请，失败不阻断下载。
 * 并发下载共用同一次申请，避免连续弹多个系统对话框。
 */
let notificationPermissionRequest: Promise<void> | null = null;

function ensureAndroidNotificationPermission(): Promise<void> {
  if (!isAndroid()) return Promise.resolve();
  notificationPermissionRequest ??= (async () => {
    try {
      if (!(await isPermissionGranted())) {
        await requestPermission();
      }
    } catch (error) {
      console.warn("请求通知权限失败:", error);
    } finally {
      notificationPermissionRequest = null;
    }
  })();
  return notificationPermissionRequest;
}

async function downloadModel(modelId: string) {
  // 同一模型只允许一个下载任务；不同模型互不影响，可同时进行。
  if (isDownloading(modelId)) return;
  setDownloading(modelId, true);
  const next = { ...progressByModel.value };
  delete next[modelId];
  progressByModel.value = next;
  try {
    await ensureAndroidNotificationPermission();
    await downloadSherpaModel(modelId);
    progressByModel.value = { ...progressByModel.value, [modelId]: 100 };
    await loadModels();
  } catch (error) {
    console.error("下载模型失败:", error);
  } finally {
    setDownloading(modelId, false);
  }
}

async function deleteModel(modelId: string) {
  if (isDownloading(modelId)) return;
  deleting.value = modelId;
  try {
    await deleteSherpaModel(modelId);
    if (selectedModelId.value === modelId) {
      selectedModelId.value = "";
    }
    await loadModels();
  } catch (error) {
    console.error("删除模型失败:", error);
  } finally {
    deleting.value = null;
  }
}

async function openModelManager() {
  try {
    await invoke("open_sherpa_onnx_model_manager");
  } catch (error) {
    console.error("打开模型管理器失败:", error);
  }
}

async function pickRefAudio() {
  try {
    const file = await open({
      multiple: false,
      filters: audioDialogFilters(),
    });
    if (typeof file !== "string") return;
    importingRefAudio.value = true;
    // 统一导入到应用数据目录并转成 WAV：Android 的 content:// URI 无法用 std::fs 读取。
    const imported = await importSherpaRefAudio(file);
    stopRefAudioPreview();
    config.value.ref_audio_path = imported.path;
    // 换音频后旧文本不再对应，先清空再自动识别。
    config.value.ref_text = "";
    uiStore.showSuccess({
      title: t("settings.sherpa.refLoaded"),
      message: imported.file_name,
    });
    void transcribeRefAudio();
  } catch (error: any) {
    const rawMessage = typeof error === "string" ? error : error?.message || String(error);
    console.error("选择参考音频失败:", error);
    const codeMessages: Record<string, string> = {
      SHERPA_REF_AUDIO_UNSUPPORTED: t("settings.sherpa.refImportUnsupported"),
      SHERPA_REF_AUDIO_OPUS: t("settings.sherpa.refImportOpus"),
      SHERPA_REF_AUDIO_TOO_LONG: t("settings.sherpa.refImportTooLong"),
    };
    uiStore.showError({
      title: t("settings.sherpa.refImportFailed"),
      message: codeMessages[rawMessage] ?? rawMessage,
    });
  } finally {
    importingRefAudio.value = false;
  }
}

/** 用本地 SenseVoice 识别参考音频并填入；识别期间手动改过文本则不覆盖。 */
async function transcribeRefAudio() {
  const path = config.value.ref_audio_path;
  if (!path) return;

  const sequence = ++refTranscribeSequence;
  const before = config.value.ref_text;
  refTranscribing.value = true;
  try {
    const text = await transcribeSherpaRefAudio(path);
    if (sequence !== refTranscribeSequence) return;
    if (config.value.ref_audio_path !== path) return;
    if (config.value.ref_text !== before) return;
    config.value.ref_text = text;
  } catch (error: any) {
    if (sequence !== refTranscribeSequence) return;
    const rawMessage = typeof error === "string" ? error : error?.message || String(error);
    console.error("识别参考文本失败:", error);
    const codeMessages: Record<string, string> = {
      SHERPA_REF_ASR_NO_MODEL: t("settings.sherpa.refTranscribeNoModel"),
      SHERPA_REF_ASR_EMPTY: t("settings.sherpa.refTranscribeEmpty"),
    };
    uiStore.showError({
      title: t("settings.sherpa.refTranscribeFailed"),
      message: codeMessages[rawMessage] ?? rawMessage,
    });
  } finally {
    if (sequence === refTranscribeSequence) refTranscribing.value = false;
  }
}

async function testVoice() {
  if (!testText.value.trim() || !selectedModelId.value) return;
  testing.value = true;
  try {
    const result = await invoke<{ success: boolean; audio_path: string } | null>(
      "test_sherpa_onnx_voice",
      {
        text: testText.value,
        settings: {
          sherpa_onnx_model_name: selectedModelId.value,
          sherpa_onnx_model_path: "",
          sherpa_onnx_model_type: config.value.model_type,
          sherpa_onnx_lang: config.value.lang,
          sherpa_onnx_voice: config.value.voice,
          sherpa_onnx_speed: config.value.speed,
          sherpa_onnx_num_steps: config.value.num_steps,
          sherpa_onnx_guidance_scale: config.value.guidance_scale,
          sherpa_onnx_num_threads: config.value.num_threads,
          sherpa_onnx_ref_audio_path: config.value.ref_audio_path,
          sherpa_onnx_ref_text: config.value.ref_text,
        },
      },
    );
    if (result?.audio_path) {
      refAudioPlaying.value = false; // 共用播放器
      playlist.value = await playLocalAudio(result.audio_path);
      playlist.value.onended = () => {
        playlist.value = null;
      };
      // 失败时也要复位，否则试听按钮会一直禁用。
      playlist.value.onerror = () => {
        playlist.value = null;
      };
    } else {
      console.warn("语音测试未返回音频路径");
    }
  } catch (error) {
    console.error("语音测试失败:", error);
  } finally {
    testing.value = false;
  }
}

function stopPreview() {
  playlist.value = null;
  stopCurrentAudio();
}

function clearRefAudio() {
  refTranscribeSequence++;
  refTranscribing.value = false;
  stopRefAudioPreview();
  config.value.ref_audio_path = "";
  config.value.ref_text = "";
}

/** 停止参考音频试听；播放器为单例。 */
function stopRefAudioPreview() {
  refAudioPlaying.value = false;
  stopCurrentAudio();
}

/** 试听已导入的参考音频（导入时已转为 WAV）。 */
async function toggleRefAudioPreview() {
  if (refAudioPlaying.value) {
    stopRefAudioPreview();
    return;
  }
  const path = config.value.ref_audio_path;
  if (!path) return;
  stopPreview();
  try {
    const audio = await playLocalAudio(path);
    refAudioPlaying.value = true;
    const done = () => {
      if (refAudioPlaying.value) refAudioPlaying.value = false;
    };
    // 用 addEventListener，避免覆盖 playLocalAudio 的 onended。
    audio.addEventListener("ended", done);
    audio.addEventListener("error", done);
  } catch (error: any) {
    refAudioPlaying.value = false;
    console.error("试听参考音频失败:", error);
    uiStore.showError({
      title: t("settings.sherpa.refPlayFailed"),
      message: typeof error === "string" ? error : error?.message || String(error),
    });
  }
}

const formatSize = (bytes: number): string => {
  if (bytes === 0) return "0 B";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB"];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + " " + sizes[i];
};
</script>

<style scoped>
.config-section {
  margin-bottom: 4px;
}

.section-title {
  display: flex;
  align-items: center;
  gap: 8px;
  color: rgba(255, 255, 255, 0.85);
  font-size: 13px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.5px;
  margin: 0 0 12px 0;
}

.section-desc {
  color: rgba(255, 255, 255, 0.45);
  font-size: 12px;
  margin: -8px 0 12px 0;
}

/* 高级设置：整行可点击折叠 */
.advanced-toggle {
  display: flex;
  width: 100%;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0;
  background: transparent;
  border: 0;
  color: inherit;
  cursor: pointer;
  text-align: left;
}

.advanced-toggle .section-title {
  margin: 0;
}

.advanced-chevron {
  flex-shrink: 0;
  color: rgba(255, 255, 255, 0.45);
  transition: transform 0.2s ease;
}

.advanced-chevron.open {
  transform: rotate(180deg);
}

.advanced-body {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid rgba(255, 255, 255, 0.08);
}

.model-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-bottom: 10px;
  max-height: 240px;
  overflow-y: auto;
}

.model-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 12px;
  background: rgba(255, 255, 255, 0.03);
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 10px;
  cursor: pointer;
  transition: all 0.15s;
}

.model-item:hover {
  background: rgba(255, 255, 255, 0.06);
  border-color: rgba(139, 92, 246, 0.25);
}

.model-item.selected {
  background: rgba(139, 92, 246, 0.12);
  border-color: rgba(139, 92, 246, 0.4);
}

.model-info {
  display: flex;
  flex-direction: column;
  gap: 2px;
  flex: 1;
  min-width: 0;
}

.model-name {
  color: white;
  font-size: 13px;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.model-meta {
  color: rgba(255, 255, 255, 0.4);
  font-size: 11px;
}

.tag-asr {
  display: inline-block;
  margin-right: 6px;
  padding: 1px 6px;
  border-radius: 4px;
  background: rgba(99, 179, 237, 0.2);
  color: rgb(99, 179, 237);
  font-size: 10px;
}

.model-actions {
  display: flex;
  gap: 4px;
  flex-shrink: 0;
  margin-left: 8px;
}

.model-progress {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 8px;
  width: 100%;
}

.progress-track {
  flex: 1;
  height: 4px;
  border-radius: 2px;
  background: rgba(255, 255, 255, 0.1);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  background: linear-gradient(90deg, rgba(139, 92, 246, 0.6), rgba(139, 92, 246, 0.9));
  border-radius: 2px;
  transition: width 0.15s ease;
}

.progress-text {
  color: rgba(139, 92, 246, 0.9);
  font-size: 11px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  min-width: 34px;
  text-align: right;
}

.no-models {
  color: rgba(255, 255, 255, 0.35);
  font-size: 12px;
  text-align: center;
  padding: 16px;
}

.config-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
}

.config-item {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.voice-count {
  margin-left: 6px;
  color: rgba(255, 255, 255, 0.45);
  font-size: 11px;
  font-weight: 400;
}

.config-label {
  color: rgba(255, 255, 255, 0.6);
  font-size: 12px;
  font-weight: 500;
}

/* 克隆模型没有音色下拉，用一行说明代替 */
.config-note {
  padding: 8px 10px;
  border: 1px dashed rgba(255, 255, 255, 0.12);
  border-radius: 8px;
  color: rgba(255, 255, 255, 0.45);
  font-size: 12px;
  line-height: 1.4;
}

.config-select,
.config-input {
  width: 100%;
  padding: 8px 10px;
  background: rgba(255, 255, 255, 0.05);
  border: 1px solid rgba(255, 255, 255, 0.1);
  border-radius: 8px;
  color: white;
  font-size: 13px;
  transition: border-color 0.15s;
}

.config-select:focus,
.config-input:focus {
  outline: none;
  border-color: rgba(139, 92, 246, 0.5);
}

.param-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 16px;
}

.param-item {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.param-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.param-hint {
  margin: 10px 0 0 0;
  color: rgba(255, 255, 255, 0.4);
  font-size: 12px;
  line-height: 1.5;
}

.param-label {
  color: rgba(255, 255, 255, 0.6);
  font-size: 12px;
}

.param-value {
  color: rgba(139, 92, 246, 0.9);
  font-size: 12px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.param-slider {
  width: 100%;
  height: 4px;
  background: rgba(255, 255, 255, 0.1);
  border-radius: 2px;
  outline: none;
  -webkit-appearance: none;
}

.param-slider::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: 14px;
  height: 14px;
  background: rgba(139, 92, 246, 0.9);
  border-radius: 50%;
  cursor: pointer;
}

.zero-shot-section {
  background: rgba(139, 92, 246, 0.04);
  border: 1px solid rgba(139, 92, 246, 0.1);
  border-radius: 12px;
  padding: 14px;
}

.ref-audio-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px;
  background: rgba(255, 255, 255, 0.03);
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 10px;
  margin-bottom: 10px;
  transition: all 0.15s;
}

.ref-audio-card.active {
  border-color: rgba(34, 197, 94, 0.3);
  background: rgba(34, 197, 94, 0.04);
}

.ref-audio-info {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  flex: 1;
}

.ref-audio-icon {
  color: rgba(255, 255, 255, 0.3);
  flex-shrink: 0;
}

.ref-audio-card.active .ref-audio-icon {
  color: rgba(34, 197, 94, 0.7);
}

.ref-audio-detail {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.ref-audio-name {
  color: white;
  font-size: 13px;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ref-audio-status {
  color: rgba(255, 255, 255, 0.4);
  font-size: 11px;
}

.ref-audio-actions {
  display: flex;
  gap: 6px;
  flex-shrink: 0;
  margin-left: 10px;
}

.ref-text-group {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ref-text-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.ref-transcribe-btn {
  color: rgba(139, 92, 246, 0.9);
  font-size: 11px;
  transition: color 0.15s;
}

.ref-transcribe-btn:hover:not(:disabled) {
  color: white;
}

.ref-transcribe-btn:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

.test-section {
  background: rgba(255, 255, 255, 0.02);
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 12px;
  padding: 14px;
}

.test-row {
  display: flex;
  gap: 8px;
}

.test-input {
  flex: 1;
}

.test-hint {
  color: rgba(255, 255, 255, 0.4);
  font-size: 11px;
  margin-top: 6px;
}

.btn-primary,
.btn-secondary {
  padding: 8px 14px;
  border: none;
  border-radius: 8px;
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition: all 0.15s;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
}

.btn-primary {
  background: rgba(139, 92, 246, 0.8);
  color: white;
}

.btn-primary:hover:not(:disabled) {
  background: rgba(139, 92, 246, 1);
}

.btn-primary:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.btn-secondary {
  background: rgba(255, 255, 255, 0.06);
  color: rgba(255, 255, 255, 0.8);
  border: 1px solid rgba(255, 255, 255, 0.1);
}

.btn-secondary:hover {
  background: rgba(255, 255, 255, 0.1);
}

.btn-danger {
  color: rgba(239, 68, 68, 0.9);
  border-color: rgba(239, 68, 68, 0.3);
}

.btn-danger:hover {
  background: rgba(239, 68, 68, 0.15);
}

.btn-block {
  width: 100%;
  justify-content: center;
}

.btn-icon {
  background: none;
  border: 1px solid rgba(255, 255, 255, 0.12);
  color: rgba(255, 255, 255, 0.7);
  cursor: pointer;
  padding: 5px;
  border-radius: 6px;
  transition: all 0.15s;
  display: flex;
  align-items: center;
  justify-content: center;
}

.btn-icon:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.btn-download {
  border-color: rgba(34, 197, 94, 0.3);
}

.btn-download:hover:not(:disabled) {
  background: rgba(34, 197, 94, 0.15);
  border-color: rgba(34, 197, 94, 0.5);
}

.btn-delete {
  border-color: rgba(239, 68, 68, 0.3);
}

.btn-delete:hover:not(:disabled) {
  background: rgba(239, 68, 68, 0.15);
  border-color: rgba(239, 68, 68, 0.5);
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 520px) {
  .config-grid,
  .param-grid {
    grid-template-columns: 1fr;
  }
  .ref-audio-card {
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }
  .ref-audio-actions {
    margin-left: 0;
  }
}
</style>
