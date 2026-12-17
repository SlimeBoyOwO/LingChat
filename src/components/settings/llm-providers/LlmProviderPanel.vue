<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <ProviderPanelHeader :title="title" @close="emit('close')" />

    <form
      v-if="panel.kind === 'edit'"
      class="flex min-h-0 flex-1 flex-col"
      @submit.prevent="saveCurrent"
    >
      <div class="min-h-0 flex-1 space-y-6 pe-1" :class="scrollAreaClass">
        <GlassSection :title="$t('settings.llmProviders.form.presets')" bare>
          <div class="stage-segment">
            <button
              v-for="preset in presets"
              :key="preset.key"
              type="button"
              :aria-pressed="isPresetActive(preset)"
              @click="applyPreset(preset)"
            >
              {{ preset.label }}
            </button>
          </div>
        </GlassSection>

        <GlassSection :title="$t('settings.llmProviders.form.sectionConnection')">
          <GlassRow :title="$t('settings.llmProviders.form.label')" stack>
            <input
              v-model="editing.label"
              type="text"
              class="stage-field"
              :placeholder="$t('settings.llmProviders.form.labelPlaceholder')"
            />
          </GlassRow>

          <GlassRow :title="$t('settings.llmProviders.form.category')">
            <select v-model="editing.category" class="stage-field w-52 cursor-pointer py-2">
              <option value="llm">{{ $t("settings.llmProviders.list.groupLlm") }}</option>
              <option value="media">{{ $t("settings.llmProviders.list.groupMedia") }}</option>
            </select>
          </GlassRow>

          <GlassRow :title="$t('settings.llmProviders.form.providerType')">
            <select
              :value="editing.provider"
              class="stage-field w-52 cursor-pointer py-2"
              @change="onProviderChange"
            >
              <option value="deepseek">DeepSeek</option>
              <option value="openai">{{ $t("settings.llmProviders.form.providerOpenai") }}</option>
              <option value="lmstudio">
                {{ $t("settings.llmProviders.form.providerLmstudio") }}
              </option>
              <option value="gemini">Gemini</option>
              <option value="minimax">MiniMax</option>
              <option value="kimicode">Kimi Code (kimi-for-coding)</option>
              <option value="codex">{{ $t("settings.llmProviders.form.providerCodex") }}</option>
            </select>
          </GlassRow>

          <GlassRow
            v-if="editing.provider === 'codex'"
            :title="$t('settings.llmProviders.codex.clientVersion')"
            stack
          >
            <input
              v-model.trim="codexClientVersion"
              type="text"
              autocomplete="off"
              spellcheck="false"
              class="stage-field"
              :aria-label="$t('settings.llmProviders.codex.clientVersion')"
              :placeholder="$t('settings.llmProviders.codex.clientVersionAuto')"
              :aria-invalid="invalidCodexVersion"
              aria-describedby="codex-client-version-hint"
              @input="resetModelList"
            />
            <p
              id="codex-client-version-hint"
              class="mt-1.5 text-xs"
              :class="invalidCodexVersion ? 'text-red-300' : 'text-(--muted)'"
            >
              {{
                invalidCodexVersion
                  ? $t("settings.llmProviders.codex.clientVersionInvalid")
                  : $t("settings.llmProviders.codex.clientVersionHint")
              }}
            </p>
          </GlassRow>

          <GlassRow :title="$t('settings.llmProviders.form.modelName')" stack>
            <input
              v-if="!hasModelDiscovery"
              v-model="editing.model"
              type="text"
              class="stage-field"
              :placeholder="
                editing.provider === 'lmstudio'
                  ? $t('settings.llmProviders.form.modelPlaceholderLmstudio')
                  : $t('settings.llmProviders.form.modelPlaceholderDefault')
              "
            />
            <template v-else>
              <div class="flex gap-2">
                <select
                  v-if="availableModels.length > 0"
                  v-model="editing.model"
                  class="stage-field min-w-0 flex-1 cursor-pointer"
                >
                  <option
                    v-if="capabilities.modelDiscovery && editing.model && !selectedModel"
                    :value="editing.model"
                  >
                    {{ editing.model }}
                  </option>
                  <option v-for="model in availableModels" :key="model.id" :value="model.id">
                    {{
                      model.display_name && model.display_name !== model.id
                        ? `${model.display_name} (${model.id})`
                        : model.id
                    }}
                  </option>
                </select>
                <input
                  v-else
                  v-model="editing.model"
                  type="text"
                  class="stage-field min-w-0 flex-1"
                  :placeholder="modelPlaceholder"
                  @input="clearDiscoveredEffort"
                />
                <button
                  type="button"
                  class="stage-btn shrink-0"
                  :disabled="loadingModels || invalidCodexVersion || discoveryBlockedByKey"
                  @click="fetchProviderModels"
                >
                  <RefreshCw :size="15" :class="{ 'animate-spin': loadingModels }" />
                  {{
                    loadingModels
                      ? $t("settings.llmProviders.form.fetchingModels")
                      : $t("settings.llmProviders.form.fetchModels")
                  }}
                </button>
              </div>
              <p
                v-if="modelsMessage"
                class="mt-1.5 text-xs whitespace-pre-wrap"
                :class="modelsError ? 'text-red-300' : 'text-(--improved)'"
              >
                {{ modelsMessage }}
              </p>
              <p v-else-if="discoveryBlockedByKey" class="mt-1.5 text-xs text-(--muted)">
                {{ $t("settings.llmProviders.form.discoveryKeyHint") }}
              </p>
            </template>
          </GlassRow>

          <!-- 推理深度：按模型声明的档位显示 -->
          <GlassRow
            v-if="showReasoningEffort"
            :title="$t('settings.llmProviders.form.reasoningEffort')"
          >
            <select v-model="editing.reasoning_effort" class="stage-field w-52 cursor-pointer py-2">
              <option :value="null">{{ reasoningDefaultLabel }}</option>
              <option v-for="effort in reasoningEffortOptions" :key="effort" :value="effort">
                {{ effortLabel(effort) }}
              </option>
            </select>
          </GlassRow>
          <GlassRow
            v-else-if="capabilities.modelDiscovery && selectedModel"
            :title="$t('settings.llmProviders.form.reasoningEffort')"
            :desc="$t('settings.llmProviders.form.effortUnavailable')"
          />

          <!-- API Key（Codex 走 OAuth 订阅登录，无需 API Key） -->
          <GlassRow
            v-if="editing.provider !== 'codex'"
            :title="$t('settings.llmProviders.form.apiKey')"
            stack
          >
            <div class="relative">
              <input
                v-model="editing.api_key"
                :type="showApiKey ? 'text' : 'password'"
                placeholder="sk-..."
                autocomplete="off"
                spellcheck="false"
                class="stage-field pe-11"
                @input="resetDiscoveredModels"
                @change="autoDiscoverModels"
              />
              <button
                type="button"
                class="stage-icon-btn absolute end-1 top-1/2 -translate-y-1/2"
                :title="
                  showApiKey
                    ? $t('settings.llmProviders.form.hideApiKey')
                    : $t('settings.llmProviders.form.showApiKey')
                "
                @click="showApiKey = !showApiKey"
              >
                <EyeOff v-if="showApiKey" :size="16" />
                <Eye v-else :size="16" />
              </button>
            </div>
          </GlassRow>

          <!-- Codex 登录区：设备码授权 ChatGPT 订阅 -->
          <GlassRow v-else :title="$t('settings.llmProviders.codex.account')" stack>
            <div class="space-y-3">
              <p
                class="text-xs"
                :class="codexStatus?.logged_in ? 'text-(--improved)' : 'text-(--muted)'"
              >
                {{
                  codexStatus?.logged_in
                    ? `● ${$t("settings.llmProviders.codex.loggedIn")}`
                    : $t("settings.llmProviders.codex.notLoggedIn")
                }}
              </p>
              <p v-if="codexStatus?.logged_in" class="font-mono text-xs break-all text-(--muted)">
                {{ codexStatus.account_id }}
              </p>

              <div v-if="codexLogin" class="stage-card flex flex-col gap-2 p-3">
                <p class="text-xs text-(--muted)">
                  {{ $t("settings.llmProviders.codex.enterCodeHint") }}
                </p>
                <p
                  class="py-1 text-center font-mono text-2xl tracking-[0.3em] text-(--stage-accent) select-all"
                >
                  {{ codexLogin.user_code }}
                </p>
                <button
                  type="button"
                  class="text-center text-xs break-all text-(--stage-accent) underline underline-offset-2"
                  @click="openUrl(codexLogin!.verification_url)"
                >
                  {{ codexLogin.verification_url }}
                </button>
              </div>

              <p
                v-if="codexLoginMessage"
                class="text-xs"
                :class="codexLoginError ? 'text-red-300' : 'text-(--improved)'"
              >
                {{ codexLoginMessage }}
              </p>

              <div class="flex gap-2">
                <template v-if="!codexStatus?.logged_in">
                  <button
                    v-if="!codexLogin"
                    type="button"
                    class="stage-btn-primary"
                    :disabled="codexLoginBusy"
                    @click="startCodexLogin"
                  >
                    {{ codexLoginBusy ? "···" : $t("settings.llmProviders.codex.login") }}
                  </button>
                  <button v-else type="button" class="stage-btn" @click="cancelCodexLogin">
                    {{ $t("settings.llmProviders.codex.cancel") }}
                  </button>
                </template>
                <button v-else type="button" class="stage-btn" @click="doCodexLogout">
                  {{ $t("settings.llmProviders.codex.logout") }}
                </button>
              </div>
            </div>
          </GlassRow>

          <GlassRow v-if="!isOAuthProvider" :title="$t('settings.llmProviders.form.baseUrl')" stack>
            <input
              v-model="editing.base_url"
              type="text"
              class="stage-field"
              :placeholder="presetBaseUrl"
              @input="resetDiscoveredModels"
              @change="autoDiscoverModels"
            />
          </GlassRow>
        </GlassSection>

        <GlassSection :title="$t('settings.llmProviders.form.sectionParams')">
          <!-- Codex Fast Mode（1.5× 速度，额度消耗更快） -->
          <GlassRow
            v-if="editing.provider === 'codex'"
            :title="$t('settings.llmProviders.codex.fastMode')"
            :desc="$t('settings.llmProviders.codex.fastModeHint')"
          >
            <Toggle
              :checked="editing.fast_mode"
              @change="(v: boolean) => (editing.fast_mode = v)"
            />
          </GlassRow>

          <GlassRow :title="$t('settings.llmProviders.form.temperature')">
            <input
              v-model.number="editing.temperature"
              type="number"
              step="0.1"
              min="0"
              max="2"
              class="stage-field w-32 py-2"
            />
          </GlassRow>

          <GlassRow :title="$t('settings.llmProviders.form.topP')">
            <input
              v-model.number="editing.top_p"
              type="number"
              step="0.05"
              min="0"
              max="1"
              class="stage-field w-32 py-2"
            />
          </GlassRow>

          <GlassRow :title="$t('settings.llmProviders.form.enableThinking')">
            <Toggle
              :checked="editing.enable_thinking"
              @change="(v: boolean) => (editing.enable_thinking = v)"
            />
          </GlassRow>

          <!-- 仅手动配置的提供商在这里使用通用思考等级。 -->
          <GlassRow
            v-if="!hasModelDiscovery"
            :title="$t('settings.llmProviders.form.thinkingLevel')"
          >
            <select
              v-model="editing.reasoning_effort"
              :disabled="!editing.enable_thinking"
              class="stage-field w-52 cursor-pointer py-2 disabled:cursor-not-allowed"
            >
              <option :value="null">{{ $t("settings.llmProviders.form.reasoningDefault") }}</option>
              <option v-for="effort in thinkingLevelOptions" :key="effort" :value="effort">
                {{ effortLabel(effort) }}
              </option>
            </select>
          </GlassRow>
        </GlassSection>

        <GlassSection :title="$t('settings.llmProviders.form.sectionMultimodal')">
          <!-- 支持识图（原生多模态）：开启后用户发图/截图直接走对话模型，不再旁白转述 -->
          <GlassRow
            :title="$t('settings.llmProviders.form.supportVision')"
            :desc="$t('settings.llmProviders.form.supportVisionHint')"
          >
            <Toggle
              :checked="editing.support_vision"
              @change="(v: boolean) => (editing.support_vision = v)"
            />
          </GlassRow>

          <!-- 原生识图压缩设置：仅启用识图时展示，默认不压缩（原图直发） -->
          <template v-if="editing.support_vision">
            <GlassRow
              :title="$t('settings.llmProviders.form.visionCompress')"
              :desc="$t('settings.llmProviders.form.visionCompressHint')"
            >
              <Toggle
                :checked="editing.vision_compress"
                @change="(v: boolean) => (editing.vision_compress = v)"
              />
            </GlassRow>
            <template v-if="editing.vision_compress">
              <GlassRow
                :title="$t('settings.llmProviders.form.visionMaxEdge')"
                :desc="$t('settings.llmProviders.form.visionMaxEdgeHint')"
              >
                <input
                  v-model.number="editing.vision_max_edge"
                  type="number"
                  step="64"
                  min="64"
                  max="8192"
                  class="stage-field w-32 py-2"
                />
              </GlassRow>
              <GlassRow
                :title="$t('settings.llmProviders.form.visionQuality')"
                :desc="$t('settings.llmProviders.form.visionQualityHint')"
              >
                <input
                  v-model.number="editing.vision_jpeg_quality"
                  type="number"
                  min="1"
                  max="100"
                  class="stage-field w-32 py-2"
                />
              </GlassRow>
            </template>
          </template>

          <!-- 支持音频输入：仅 OpenAI 兼容 / LM Studio / Gemini 协议能承载音频 -->
          <GlassRow
            v-if="audioCapable"
            :title="$t('settings.llmProviders.form.supportAudio')"
            :desc="$t('settings.llmProviders.form.supportAudioHint')"
          >
            <Toggle
              :checked="editing.support_audio"
              @change="(v: boolean) => (editing.support_audio = v)"
            />
          </GlassRow>
        </GlassSection>
      </div>

      <footer
        class="mt-3 flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-(--rule) pt-3"
      >
        <p
          v-if="saveMessage"
          class="me-auto min-w-0 flex-1 text-xs break-words"
          :class="saveError ? 'text-red-300' : 'text-(--improved)'"
        >
          {{ saveMessage }}
        </p>
        <button type="button" class="stage-btn" @click="emit('close')">
          {{ $t("settings.llmProviders.form.cancel") }}
        </button>
        <button type="submit" class="stage-btn-primary" :disabled="invalidCodexVersion">
          <Save :size="15" />
          {{ $t("settings.llmProviders.form.save") }}
        </button>
      </footer>
    </form>

    <div v-else class="flex min-h-0 flex-1 flex-col gap-4">
      <div class="flex shrink-0 gap-2">
        <input
          v-model="testMessage"
          type="text"
          class="stage-field min-w-0 flex-1"
          :placeholder="$t('settings.llmProviders.test.placeholder')"
          @keydown.enter="doTest"
        />
        <button
          type="button"
          class="stage-btn-primary shrink-0"
          :disabled="testing || !testMessage.trim()"
          @click="doTest"
        >
          <Send :size="15" />
          {{
            testing
              ? $t("settings.llmProviders.test.testing")
              : $t("settings.llmProviders.test.send")
          }}
        </button>
      </div>

      <div class="stage-card min-h-0 flex-1 p-4 text-sm" :class="scrollAreaClass">
        <div v-if="testing" class="flex items-center gap-2 text-(--muted)">
          <LoaderCircle :size="16" class="animate-spin text-(--stage-accent)" />
          {{ $t("settings.llmProviders.test.waiting") }}
        </div>
        <p v-else-if="testError" class="whitespace-pre-wrap text-red-300">{{ testError }}</p>
        <p v-else-if="testResponse" class="leading-relaxed whitespace-pre-wrap text-(--ink)">
          {{ testResponse }}
        </p>
        <p v-else class="text-(--muted)">{{ $t("settings.llmProviders.test.hint") }}</p>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onUnmounted, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Eye, EyeOff, LoaderCircle, RefreshCw, Save, Send } from "@lucide/vue";
import { Toggle } from "@/components/base";
import GlassRow from "@/components/ui/GlassRow.vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import { useLlmProvidersStore } from "@/stores/modules/llm-providers";
import {
  listLlmModels,
  type LlmModelInfo,
  type LlmProviderConfig,
} from "@/api/services/llm-providers";
import {
  codexAuthStatus,
  codexStartLogin,
  codexPollLogin,
  codexLogout,
  type CodexAuthStatus,
  type DeviceLoginStart,
} from "@/api/services/codex";
import { llmPresets as presets, capabilitiesFor, type LlmPreset } from "@/constants/llm-presets";
import ProviderPanelHeader from "./ProviderPanelHeader.vue";
import { scrollAreaClass, type ProviderPanel } from "./shared";

const props = defineProps<{ panel: Exclude<ProviderPanel, { kind: "image" }> }>();
const emit = defineEmits<{ close: []; saved: [id: string] }>();

const store = useLlmProvidersStore();
const { t } = useI18n();

const editing = reactive<LlmProviderConfig>(emptyProvider());
const codexClientVersion = ref("");
const showApiKey = ref(false);
const saveMessage = ref("");
const saveError = ref(false);
const lmstudioAutoFilled = ref(false);
const kimicodeAutoFilled = ref(false);
const availableModels = ref<LlmModelInfo[]>([]);
const loadingModels = ref(false);
let modelRequestId = 0;
const modelsMessage = ref("");
const modelsError = ref(false);

// Codex（ChatGPT 订阅）登录状态；codexLogin 非 null 时展示用户码与等待状态
const codexStatus = ref<CodexAuthStatus | null>(null);
const codexLogin = ref<DeviceLoginStart | null>(null);
const codexLoginMessage = ref("");
const codexLoginError = ref(false);
const codexLoginBusy = ref(false);
let codexPollTimer: ReturnType<typeof setInterval> | null = null;

const testMessage = ref("");
const testResponse = ref("");
const testError = ref("");
const testing = ref(false);

const title = computed(() => {
  if (props.panel.kind === "test") {
    const p = props.panel.provider;
    return t("settings.llmProviders.panel.testTitle", { name: p.label || p.model || "" });
  }
  return editing.id
    ? t("settings.llmProviders.panel.editTitle")
    : t("settings.llmProviders.panel.addTitle");
});

function emptyProvider(): LlmProviderConfig {
  return {
    id: "",
    label: "",
    provider: "deepseek",
    model: "deepseek-flash",
    api_key: "",
    base_url: "https://api.deepseek.com",
    temperature: null,
    top_p: null,
    enable_thinking: false,
    reasoning_effort: null,
    fast_mode: false,
    support_vision: false,
    vision_compress: false,
    vision_max_edge: 2048,
    vision_jpeg_quality: 85,
    category: "llm",
    support_audio: false,
  };
}

const audioCapable = computed(() => ["openai", "lmstudio", "gemini"].includes(editing.provider));

// OAuth 订阅类提供商（Kimi Code / OpenAI Codex）：免填 base_url，模型走自动发现
const isOAuthProvider = computed(
  () => editing.provider === "kimicode" || editing.provider === "codex",
);
// 提供商差异统一走能力表（constants/llm-presets.ts），组件不再按提供商名字写分支
const capabilities = computed(() => capabilitiesFor(editing.provider));
const hasModelDiscovery = computed(
  () => isOAuthProvider.value || capabilities.value.modelDiscovery,
);
// 获取模型前必须先填 Key 的提供商：空 Key 时禁用刷新并给出提示
const discoveryBlockedByKey = computed(
  () => capabilities.value.discoveryRequiresKey && !editing.api_key.trim(),
);
// 预设的默认地址（无预设时回退 DeepSeek 官方地址）
const presetBaseUrl = computed(
  () =>
    presets.find((preset) => preset.provider === editing.provider)?.base_url ||
    "https://api.deepseek.com",
);
const selectedModel = computed(() =>
  availableModels.value.find((model) => model.id === editing.model),
);
const modelPlaceholder = computed(() => {
  if (editing.provider === "codex") return "gpt-5.6-sol";
  if (editing.provider === "kimicode") return "kimi-for-coding";
  return t("settings.llmProviders.form.modelPlaceholderDefault");
});
const invalidCodexVersion = computed(() => {
  if (editing.provider !== "codex") return false;
  const version = codexClientVersion.value.trim();
  return version !== "" && version.toLowerCase() !== "auto" && !/^\d+\.\d+\.\d+$/.test(version);
});

// 推理深度档位完全由模型声明的 think_efforts.valid_efforts 驱动：
// 列表非空时按其渲染档位；为空（思考常开、不可调档）或列表尚未加载时不显示
const reasoningEffortOptions = computed<string[]>(() => {
  return selectedModel.value?.think_efforts?.valid_efforts ?? [];
});
const showReasoningEffort = computed(() => reasoningEffortOptions.value.length > 0);
const reasoningDefaultLabel = computed(() => {
  const label = t("settings.llmProviders.form.reasoningDefault");
  const effort = selectedModel.value?.think_efforts?.default_effort;
  return effort ? `${label} · ${effortLabel(effort)}` : label;
});

// 非 OAuth 提供商的思考等级固定档位（仅开启思考模式时生效）
const thinkingLevelOptions = ["low", "medium", "high", "xhigh", "max"];

function effortLabel(effort: string): string {
  const labels: Record<string, string> = {
    off: t("settings.llmProviders.form.effortOff"),
    minimal: t("settings.llmProviders.form.effortMinimal"),
    low: t("settings.llmProviders.form.effortLow"),
    medium: t("settings.llmProviders.form.effortMedium"),
    high: t("settings.llmProviders.form.effortHigh"),
    xhigh: t("settings.llmProviders.form.effortXhigh"),
    max: t("settings.llmProviders.form.effortMax"),
  };
  return labels[effort] ?? effort;
}

// 切到不可调档的模型/提供商，或已选档位不在新模型的档位列表中时清空，避免残留值发往其他模型；
// OAuth 模型列表尚未加载时无法判断能力，先保留已配置值
watch(
  [() => editing.provider, () => editing.model, reasoningEffortOptions],
  ([, model], [, previousModel]) => {
    if (hasModelDiscovery.value && availableModels.value.length === 0) return;
    const options = hasModelDiscovery.value ? reasoningEffortOptions.value : thinkingLevelOptions;
    if (capabilities.value.modelDiscovery && !options.length && model === previousModel) return;
    if (
      !options.length ||
      (editing.reasoning_effort && !options.includes(editing.reasoning_effort))
    ) {
      editing.reasoning_effort = null;
    }
  },
);

function resetModelList() {
  modelRequestId++;
  loadingModels.value = false;
  availableModels.value = [];
  modelsMessage.value = "";
  modelsError.value = false;
}

function resetDiscoveredModels() {
  if (capabilities.value.modelDiscovery) resetModelList();
}

function clearDiscoveredEffort() {
  if (capabilities.value.modelDiscovery) editing.reasoning_effort = null;
}

function autoDiscoverModels() {
  if (capabilities.value.modelDiscovery && editing.api_key.trim()) void fetchProviderModels();
}

function setProvider(provider: string) {
  if (
    provider !== editing.provider &&
    (capabilitiesFor(provider).clearKeyOnSwitch || capabilities.value.clearKeyOnSwitch)
  ) {
    editing.api_key = "";
    editing.reasoning_effort = null;
  }
  editing.provider = provider;
}

function isPresetActive(preset: LlmPreset) {
  return (
    editing.label === preset.label &&
    editing.provider === preset.provider &&
    (editing.model === preset.model || preset.model === "")
  );
}

function applyPreset(preset: LlmPreset) {
  editing.label = preset.label;
  setProvider(preset.provider);
  editing.model = preset.model;
  editing.base_url = preset.base_url;
  lmstudioAutoFilled.value = false;
  kimicodeAutoFilled.value = false;
  resetModelList();
  if (preset.provider === "codex") {
    fetchProviderModels();
    refreshCodexStatus();
  }
  autoDiscoverModels();
}

// LM Studio 本质是 OpenAI 协议，这里只帮用户预填默认地址和假 key
function onProviderChange(event: Event) {
  setProvider((event.target as HTMLSelectElement).value);
  resetModelList();
  if (editing.provider === "deepseek") {
    editing.model = "deepseek-flash";
    editing.base_url = "https://api.deepseek.com";
  } else if (editing.provider === "lmstudio") {
    editing.base_url = "http://localhost:1234/v1";
    editing.api_key = "sk-lingchat70";
    lmstudioAutoFilled.value = true;
  } else if (editing.provider === "kimicode") {
    editing.model = "kimi-for-coding";
    editing.base_url = "https://api.kimi.com/coding";
    kimicodeAutoFilled.value = true;
  } else if (capabilities.value.modelDiscovery) {
    // 在线发现模型的提供商：预填预设默认值（模型留空待发现），地址取预设
    const preset = presets.find((item) => item.provider === editing.provider);
    editing.model = preset?.model ?? "";
    editing.base_url = preset?.base_url ?? "";
  } else if (editing.provider === "codex") {
    // Codex：OAuth 订阅，无需 key/base_url；模型从登录账号在线发现
    editing.model = "gpt-5.6-sol";
    editing.base_url = "";
    editing.api_key = "";
    fetchProviderModels();
    refreshCodexStatus();
  } else {
    // 仅清除自动填入的默认值，不误伤用户手写的相同值
    if (lmstudioAutoFilled.value) {
      if (editing.base_url === "http://localhost:1234/v1") editing.base_url = "";
      if (editing.api_key === "sk-lingchat70") editing.api_key = "";
      lmstudioAutoFilled.value = false;
    }
    if (kimicodeAutoFilled.value) {
      if (editing.model === "kimi-for-coding") editing.model = "";
      if (editing.base_url === "https://api.kimi.com/coding") editing.base_url = "";
      kimicodeAutoFilled.value = false;
    }
  }
}

async function saveCurrent() {
  if (invalidCodexVersion.value) return;
  saveMessage.value = "";
  saveError.value = false;
  try {
    const version = editing.provider === "codex" ? codexClientVersion.value : undefined;
    await store.saveProvider({ ...editing }, version);
    saveMessage.value = t("settings.llmProviders.msg.saveSuccess");
    if (!editing.id) {
      const saved = store.providers.find(
        (p) => p.label === editing.label && p.model === editing.model,
      );
      if (saved) {
        editing.id = saved.id;
        emit("saved", saved.id);
      }
    }
  } catch (e) {
    saveMessage.value = t("settings.llmProviders.msg.saveFailed", { error: e });
    saveError.value = true;
  }
}

/** 命令返回结构化 { code, detail }：code 对应 i18n 文案，detail 为原始错误 */
function llmErrorText(error: any): string {
  const code = error?.code || "other";
  const raw = error?.detail || (typeof error === "string" ? error : "");
  return t(`stores.llmErrors.${code}`) + (raw ? `\n原始错误：${raw}` : "");
}

async function fetchProviderModels() {
  if (loadingModels.value || invalidCodexVersion.value || discoveryBlockedByKey.value) return;
  const requestId = ++modelRequestId;
  loadingModels.value = true;
  modelsMessage.value = "";
  modelsError.value = false;
  try {
    const version = editing.provider === "codex" ? codexClientVersion.value : undefined;
    const models = await listLlmModels({ ...editing }, version);
    if (requestId !== modelRequestId) return;
    availableModels.value = models;
    if (
      !editing.model.trim() ||
      (!capabilities.value.modelDiscovery && !models.some((model) => model.id === editing.model))
    ) {
      editing.model = models[0]?.id ?? editing.model;
    }
    modelsMessage.value = t("settings.llmProviders.msg.modelsFetched", { count: models.length });
  } catch (error) {
    if (requestId !== modelRequestId) return;
    availableModels.value = [];
    modelsMessage.value = llmErrorText(error);
    modelsError.value = true;
  } finally {
    if (requestId === modelRequestId) loadingModels.value = false;
  }
}

async function doTest() {
  if (props.panel.kind !== "test" || testing.value || !testMessage.value.trim()) return;
  testing.value = true;
  testResponse.value = "";
  testError.value = "";
  try {
    testResponse.value = await invoke<string>("test_llm_provider", {
      provider: props.panel.provider,
      message: testMessage.value,
    });
  } catch (e) {
    testError.value = llmErrorText(e);
  } finally {
    testing.value = false;
  }
}

// Codex 设备码登录流程
async function refreshCodexStatus() {
  try {
    codexStatus.value = await codexAuthStatus();
  } catch {
    codexStatus.value = null;
  }
}

function stopCodexPolling() {
  if (codexPollTimer) {
    clearInterval(codexPollTimer);
    codexPollTimer = null;
  }
}

async function startCodexLogin() {
  if (codexLoginBusy.value) return;
  codexLoginBusy.value = true;
  codexLoginError.value = false;
  codexLoginMessage.value = "";
  stopCodexPolling();
  try {
    const start = await codexStartLogin();
    codexLogin.value = start;
    codexLoginMessage.value = t("settings.llmProviders.codex.waitingAuth");
    openUrl(start.verification_url).catch(() => {});
    let interval = Math.max(2, start.interval) * 1000;
    const startPolling = (ms: number) => {
      stopCodexPolling();
      codexPollTimer = setInterval(async () => {
        const login = codexLogin.value;
        if (!login) {
          stopCodexPolling();
          return;
        }
        try {
          const result = await codexPollLogin(login.device_auth_id, login.user_code);
          if (result.status === "slow_down") {
            interval += 5000;
            startPolling(interval);
          } else if (result.status === "complete") {
            stopCodexPolling();
            codexLogin.value = null;
            codexLoginError.value = false;
            codexLoginMessage.value = t("settings.llmProviders.codex.loginSuccess");
            await refreshCodexStatus();
            if (editing.provider === "codex") {
              resetModelList();
              await fetchProviderModels();
            }
          }
        } catch (e: any) {
          stopCodexPolling();
          codexLogin.value = null;
          codexLoginError.value = true;
          codexLoginMessage.value = t("settings.llmProviders.codex.loginFailed", {
            error: String(e?.message ?? e),
          });
        }
      }, ms);
    };
    startPolling(interval);
  } catch (e: any) {
    codexLoginError.value = true;
    codexLoginMessage.value = t("settings.llmProviders.codex.loginFailed", {
      error: String(e?.message ?? e),
    });
  } finally {
    codexLoginBusy.value = false;
  }
}

function cancelCodexLogin() {
  stopCodexPolling();
  codexLogin.value = null;
  codexLoginMessage.value = "";
  codexLoginError.value = false;
}

async function doCodexLogout() {
  try {
    await codexLogout();
  } catch {
    /* 本地文件清理失败可忽略 */
  }
  await refreshCodexStatus();
  if (editing.provider === "codex") resetModelList();
}

// 面板每次打开都会重新挂载，这里按打开参数初始化表单
if (props.panel.kind === "edit") {
  const source = props.panel.provider;
  Object.assign(editing, source ?? { category: props.panel.category });
  codexClientVersion.value = source ? (store.codexClientVersions[source.id] ?? "") : "";
  // Kimi Code 已有密钥时自动拉取模型列表，以便按模型能力显示推理深度
  if (editing.provider === "kimicode" && editing.api_key.trim()) fetchProviderModels();
  autoDiscoverModels();
  if (editing.provider === "codex") {
    fetchProviderModels();
    refreshCodexStatus();
  }
}

onUnmounted(() => {
  modelRequestId++;
  stopCodexPolling();
});
</script>
