<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="mb-4 flex shrink-0 items-center justify-between">
      <button
        v-if="uiStore.isNarrowScreen"
        class="flex items-center gap-1.5 rounded-lg px-2 py-1 text-sm text-white/70 transition-colors hover:bg-white/10 hover:text-white"
        @click="emit('close')"
      >
        <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
          <path
            stroke-linecap="round"
            stroke-linejoin="round"
            stroke-width="2"
            d="M15 19l-7-7 7-7"
          />
        </svg>
        {{ $t("settings.llmProviders.panel.backToList") }}
      </button>
      <template v-else>
        <h3 class="text-base font-semibold text-white">{{ title }}</h3>
        <button
          class="rounded-lg p-1 text-white/50 transition-colors hover:bg-white/10 hover:text-white"
          @click="emit('close')"
        >
          <svg class="h-5 w-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="2"
              d="M6 18L18 6M6 6l12 12"
            />
          </svg>
        </button>
      </template>
    </div>

    <form
      v-if="panel.kind === 'edit'"
      class="flex flex-1 flex-col gap-4 overflow-y-auto pr-1"
      @submit.prevent="saveCurrent"
    >
      <div class="flex flex-col gap-2">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.presets")
        }}</label>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="preset in presets"
            :key="preset.key"
            type="button"
            class="rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors"
            :class="
              editing.label === preset.label &&
              editing.provider === preset.provider &&
              editing.model === preset.model
                ? 'bg-brand/20 text-brand border-brand/40'
                : `border-white/15 bg-white/5 text-white/60 hover:border-white/25 hover:bg-white/10 hover:text-white/80`
            "
            @click="applyPreset(preset)"
          >
            {{ preset.label }}
          </button>
        </div>
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.label")
        }}</label>
        <input
          v-model="editing.label"
          type="text"
          :placeholder="$t('settings.llmProviders.form.labelPlaceholder')"
          :class="inputClass"
        />
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.category")
        }}</label>
        <div class="relative">
          <select v-model="editing.category" :class="selectClass">
            <option value="llm" class="bg-gray-800 text-white">
              {{ $t("settings.llmProviders.list.groupLlm") }}
            </option>
            <option value="media" class="bg-gray-800 text-white">
              {{ $t("settings.llmProviders.list.groupMedia") }}
            </option>
          </select>
          <SelectChevron />
        </div>
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.providerType")
        }}</label>
        <div class="relative">
          <select v-model="editing.provider" :class="selectClass" @change="onProviderChange">
            <option value="deepseek" class="bg-gray-800 text-white">DeepSeek</option>
            <option value="openai" class="bg-gray-800 text-white">
              {{ $t("settings.llmProviders.form.providerOpenai") }}
            </option>
            <option value="lmstudio" class="bg-gray-800 text-white">
              {{ $t("settings.llmProviders.form.providerLmstudio") }}
            </option>
            <option value="gemini" class="bg-gray-800 text-white">Gemini</option>
            <option value="kimicode" class="bg-gray-800 text-white">
              Kimi Code (kimi-for-coding)
            </option>
            <option value="codex" class="bg-gray-800 text-white">
              {{ $t("settings.llmProviders.form.providerCodex") }}
            </option>
          </select>
          <SelectChevron />
        </div>
      </div>

      <div v-if="editing.provider === 'codex'" class="flex flex-col gap-1">
        <label for="codex-client-version" class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.codex.clientVersion")
        }}</label>
        <input
          id="codex-client-version"
          v-model.trim="codexClientVersion"
          type="text"
          autocomplete="off"
          spellcheck="false"
          :placeholder="$t('settings.llmProviders.codex.clientVersionAuto')"
          :aria-invalid="invalidCodexVersion"
          aria-describedby="codex-client-version-hint"
          class="focus:border-brand rounded-lg border border-white/20 bg-white/10 px-3 py-2 text-sm text-white transition-colors outline-none placeholder:text-white/40"
          @input="resetModelList"
        />
        <p
          id="codex-client-version-hint"
          class="text-xs"
          :class="invalidCodexVersion ? 'text-red-400' : 'text-white/50'"
        >
          {{
            invalidCodexVersion
              ? $t("settings.llmProviders.codex.clientVersionInvalid")
              : $t("settings.llmProviders.codex.clientVersionHint")
          }}
        </p>
      </div>

      <div v-if="!isOAuthProvider" class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.modelName")
        }}</label>
        <input
          v-model="editing.model"
          type="text"
          :placeholder="
            editing.provider === 'lmstudio'
              ? $t('settings.llmProviders.form.modelPlaceholderLmstudio')
              : $t('settings.llmProviders.form.modelPlaceholderDefault')
          "
          :class="inputClass"
        />
      </div>

      <!-- OAuth 提供商：模型在线发现 -->
      <div v-else class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.modelName")
        }}</label>
        <div class="flex gap-2">
          <div v-if="availableModels.length > 0" class="relative min-w-0 flex-1">
            <select v-model="editing.model" :class="selectClass">
              <option
                v-for="model in availableModels"
                :key="model.id"
                :value="model.id"
                class="bg-gray-800 text-white"
              >
                {{ model.display_name ? `${model.display_name} (${model.id})` : model.id }}
              </option>
            </select>
            <SelectChevron />
          </div>
          <input
            v-else
            v-model="editing.model"
            type="text"
            :placeholder="editing.provider === 'codex' ? 'gpt-5.6-sol' : 'kimi-for-coding'"
            class="min-w-0 flex-1"
            :class="inputClass"
          />
          <button
            type="button"
            class="bg-brand/80 hover:bg-brand shrink-0 rounded-lg px-3 py-2 text-sm text-white transition-colors disabled:cursor-not-allowed disabled:opacity-50"
            :disabled="loadingModels || invalidCodexVersion"
            @click="fetchProviderModels"
          >
            {{
              loadingModels
                ? $t("settings.llmProviders.form.fetchingModels")
                : $t("settings.llmProviders.form.fetchModels")
            }}
          </button>
        </div>
        <p
          v-if="modelsMessage"
          class="text-xs"
          :class="modelsError ? 'text-red-400' : 'text-green-400'"
        >
          {{ modelsMessage }}
        </p>
      </div>

      <!-- 推理深度：按模型声明的档位显示 -->
      <div v-if="showReasoningEffort" class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.reasoningEffort")
        }}</label>
        <div class="relative">
          <select v-model="editing.reasoning_effort" :class="selectClass">
            <option :value="null" class="bg-gray-800 text-white">
              {{ $t("settings.llmProviders.form.reasoningDefault") }}
            </option>
            <option
              v-for="effort in reasoningEffortOptions"
              :key="effort"
              :value="effort"
              class="bg-gray-800 text-white"
            >
              {{ effortLabel(effort) }}
            </option>
          </select>
          <SelectChevron />
        </div>
      </div>

      <!-- API Key（Codex 走 OAuth 订阅登录，无需 API Key） -->
      <div v-if="editing.provider !== 'codex'" class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.apiKey")
        }}</label>
        <div class="relative">
          <input
            v-model="editing.api_key"
            :type="showApiKey ? 'text' : 'password'"
            placeholder="sk-..."
            autocomplete="off"
            spellcheck="false"
            class="w-full pr-9"
            :class="inputClass"
          />
          <button
            type="button"
            class="absolute inset-y-0 right-0 flex items-center px-2.5 text-white/40 transition-colors hover:text-white/80"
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
      </div>

      <!-- Codex 登录区：设备码授权 ChatGPT 订阅 -->
      <div v-else class="flex flex-col gap-2 rounded-lg border border-white/10 bg-white/5 p-3">
        <div class="flex items-center justify-between">
          <span class="text-xs font-medium text-white/60">{{
            $t("settings.llmProviders.codex.account")
          }}</span>
          <span v-if="codexStatus?.logged_in" class="text-xs text-green-400">
            ● {{ $t("settings.llmProviders.codex.loggedIn") }}
          </span>
          <span v-else class="text-xs text-white/40">{{
            $t("settings.llmProviders.codex.notLoggedIn")
          }}</span>
        </div>
        <div v-if="codexStatus?.logged_in" class="font-mono text-xs break-all text-white/50">
          {{ codexStatus.account_id }}
        </div>

        <div v-if="codexLogin" class="flex flex-col gap-2 rounded bg-black/30 p-3">
          <div class="text-xs text-white/60">
            {{ $t("settings.llmProviders.codex.enterCodeHint") }}
          </div>
          <div class="text-brand py-1 text-center font-mono text-2xl tracking-[0.3em] select-all">
            {{ codexLogin.user_code }}
          </div>
          <button
            type="button"
            class="text-brand text-center text-xs break-all underline underline-offset-2"
            @click="openUrl(codexLogin!.verification_url)"
          >
            {{ codexLogin.verification_url }}
          </button>
        </div>

        <p
          v-if="codexLoginMessage"
          class="text-xs"
          :class="codexLoginError ? 'text-red-400' : 'text-green-400'"
        >
          {{ codexLoginMessage }}
        </p>

        <div class="flex gap-2">
          <template v-if="!codexStatus?.logged_in">
            <button
              v-if="!codexLogin"
              type="button"
              class="bg-brand/80 hover:bg-brand rounded-lg px-3 py-1.5 text-xs text-white transition-colors disabled:cursor-not-allowed disabled:opacity-50"
              :disabled="codexLoginBusy"
              @click="startCodexLogin"
            >
              {{ codexLoginBusy ? "···" : $t("settings.llmProviders.codex.login") }}
            </button>
            <button
              v-else
              type="button"
              class="rounded-lg bg-white/10 px-3 py-1.5 text-xs text-white/70 transition-colors hover:bg-white/20"
              @click="cancelCodexLogin"
            >
              {{ $t("settings.llmProviders.codex.cancel") }}
            </button>
          </template>
          <button
            v-else
            type="button"
            class="rounded-lg bg-white/10 px-3 py-1.5 text-xs text-white/70 transition-colors hover:bg-white/20"
            @click="doCodexLogout"
          >
            {{ $t("settings.llmProviders.codex.logout") }}
          </button>
        </div>
      </div>

      <div v-if="!isOAuthProvider" class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.baseUrl")
        }}</label>
        <input
          v-model="editing.base_url"
          type="text"
          placeholder="https://api.deepseek.com"
          :class="inputClass"
        />
      </div>

      <!-- Codex Fast Mode（1.5× 速度，额度消耗更快） -->
      <div
        v-if="editing.provider === 'codex'"
        class="flex items-center justify-between rounded-lg border border-white/10 bg-white/5 px-3 py-2"
      >
        <div class="flex flex-col gap-0.5">
          <span class="text-xs font-medium text-white/60">{{
            $t("settings.llmProviders.codex.fastMode")
          }}</span>
          <span class="text-[11px] text-white/35">{{
            $t("settings.llmProviders.codex.fastModeHint")
          }}</span>
        </div>
        <button
          type="button"
          class="relative h-6 w-11 shrink-0 rounded-full transition-colors duration-200"
          :class="editing.fast_mode ? 'bg-brand' : 'bg-white/15'"
          @click="editing.fast_mode = !editing.fast_mode"
        >
          <span
            class="absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all duration-200"
            :class="editing.fast_mode ? 'left-5.5' : 'left-0.5'"
          ></span>
        </button>
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.temperature")
        }}</label>
        <input
          v-model.number="editing.temperature"
          type="number"
          step="0.1"
          min="0"
          max="2"
          :class="inputClass"
        />
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.topP")
        }}</label>
        <input
          v-model.number="editing.top_p"
          type="number"
          step="0.05"
          min="0"
          max="1"
          :class="inputClass"
        />
      </div>

      <label class="flex cursor-pointer items-center gap-3">
        <span class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.enableThinking")
        }}</span>
        <div class="relative">
          <input v-model="editing.enable_thinking" type="checkbox" class="peer sr-only" />
          <div
            class="peer-checked:bg-brand peer-checked:border-brand h-5 w-9 rounded-full border border-white/20 bg-white/10 transition-colors"
          ></div>
          <div
            class="absolute top-0.5 left-0.5 h-4 w-4 rounded-full bg-white transition-transform peer-checked:translate-x-4"
          ></div>
        </div>
      </label>

      <!-- 思考等级：仅在开启思考模式时可调整（OAuth 提供商走上方按模型能力渲染的下拉） -->
      <div v-if="!isOAuthProvider" class="flex flex-col gap-1">
        <label class="text-xs font-medium text-white/60">{{
          $t("settings.llmProviders.form.thinkingLevel")
        }}</label>
        <div class="relative">
          <select
            v-model="editing.reasoning_effort"
            :disabled="!editing.enable_thinking"
            :class="selectClass"
          >
            <option :value="null" class="bg-gray-800 text-white">
              {{ $t("settings.llmProviders.form.reasoningDefault") }}
            </option>
            <option
              v-for="effort in thinkingLevelOptions"
              :key="effort"
              :value="effort"
              class="bg-gray-800 text-white"
            >
              {{ effortLabel(effort) }}
            </option>
          </select>
          <SelectChevron />
        </div>
      </div>

      <!-- 支持识图（原生多模态）：勾选后用户发图/截图直接走对话模型，不再旁白转述 -->
      <div
        class="flex items-center justify-between rounded-lg border border-white/10 bg-white/5 px-3 py-2"
      >
        <div class="flex flex-col gap-0.5">
          <span class="text-xs font-medium text-white/60">{{
            $t("settings.llmProviders.form.supportVision")
          }}</span>
          <span class="text-[11px] text-white/35">{{
            $t("settings.llmProviders.form.supportVisionHint")
          }}</span>
        </div>
        <button
          type="button"
          class="relative h-6 w-11 shrink-0 rounded-full transition-colors duration-200"
          :class="editing.support_vision ? 'bg-brand' : 'bg-white/15'"
          @click="editing.support_vision = !editing.support_vision"
        >
          <span
            class="absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all duration-200"
            :class="editing.support_vision ? 'left-[22px]' : 'left-0.5'"
          ></span>
        </button>
      </div>

      <!-- 原生识图压缩设置：仅启用识图时展示，默认不压缩（原图直发） -->
      <div
        v-if="editing.support_vision"
        class="flex flex-col gap-3 rounded-lg border border-white/10 bg-white/5 p-3"
      >
        <div class="flex items-center justify-between">
          <div class="flex flex-col gap-0.5">
            <span class="text-xs font-medium text-white/60">{{
              $t("settings.llmProviders.form.visionCompress")
            }}</span>
            <span class="text-[11px] text-white/35">{{
              $t("settings.llmProviders.form.visionCompressHint")
            }}</span>
          </div>
          <button
            type="button"
            class="relative h-6 w-11 shrink-0 rounded-full transition-colors duration-200"
            :class="editing.vision_compress ? 'bg-brand' : 'bg-white/15'"
            @click="editing.vision_compress = !editing.vision_compress"
          >
            <span
              class="absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all duration-200"
              :class="editing.vision_compress ? 'left-[22px]' : 'left-0.5'"
            ></span>
          </button>
        </div>

        <template v-if="editing.vision_compress">
          <div class="flex flex-col gap-1">
            <label class="text-xs font-medium text-white/60">{{
              $t("settings.llmProviders.form.visionMaxEdge")
            }}</label>
            <input
              v-model.number="editing.vision_max_edge"
              type="number"
              step="64"
              min="64"
              max="8192"
              :class="inputClass"
            />
            <span class="text-[11px] text-white/30">{{
              $t("settings.llmProviders.form.visionMaxEdgeHint")
            }}</span>
          </div>

          <div class="flex flex-col gap-1">
            <label class="text-xs font-medium text-white/60">{{
              $t("settings.llmProviders.form.visionQuality")
            }}</label>
            <input
              v-model.number="editing.vision_jpeg_quality"
              type="number"
              min="1"
              max="100"
              :class="inputClass"
            />
            <span class="text-[11px] text-white/30">{{
              $t("settings.llmProviders.form.visionQualityHint")
            }}</span>
          </div>
        </template>
      </div>

      <!-- 支持音频输入：仅 OpenAI 兼容 / LM Studio / Gemini 协议能承载音频 -->
      <div
        v-if="audioCapable"
        class="flex items-center justify-between rounded-lg border border-white/10 bg-white/5 px-3 py-2"
      >
        <div class="flex flex-col gap-0.5">
          <span class="text-xs font-medium text-white/60">{{
            $t("settings.llmProviders.form.supportAudio")
          }}</span>
          <span class="text-[11px] text-white/35">{{
            $t("settings.llmProviders.form.supportAudioHint")
          }}</span>
        </div>
        <button
          type="button"
          class="relative h-6 w-11 shrink-0 rounded-full transition-colors duration-200"
          :class="editing.support_audio ? 'bg-brand' : 'bg-white/15'"
          @click="editing.support_audio = !editing.support_audio"
        >
          <span
            class="absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all duration-200"
            :class="editing.support_audio ? 'left-[22px]' : 'left-0.5'"
          ></span>
        </button>
      </div>

      <div class="flex gap-3 pt-2">
        <button
          type="submit"
          class="bg-brand hover:bg-brand/80 rounded-lg px-5 py-2 text-sm font-medium text-white transition-colors disabled:cursor-not-allowed disabled:opacity-50"
          :disabled="invalidCodexVersion"
        >
          {{ $t("settings.llmProviders.form.save") }}
        </button>
        <button
          type="button"
          class="rounded-lg bg-white/10 px-5 py-2 text-sm text-white/70 transition-colors hover:bg-white/20"
          @click="emit('close')"
        >
          {{ $t("settings.llmProviders.form.cancel") }}
        </button>
      </div>

      <p v-if="saveMessage" class="text-xs" :class="saveError ? 'text-red-400' : 'text-green-400'">
        {{ saveMessage }}
      </p>
    </form>

    <div v-else class="flex min-h-0 flex-1 flex-col gap-4">
      <div class="flex gap-2">
        <input
          v-model="testMessage"
          type="text"
          :placeholder="$t('settings.llmProviders.test.placeholder')"
          class="flex-1"
          :class="inputClass"
          @keydown.enter="doTest"
        />
        <button
          class="bg-brand hover:bg-brand/80 rounded-lg px-4 py-2 text-sm font-medium text-white transition-colors disabled:cursor-not-allowed disabled:opacity-50"
          :disabled="testing || !testMessage.trim()"
          @click="doTest"
        >
          {{
            testing
              ? $t("settings.llmProviders.test.testing")
              : $t("settings.llmProviders.test.send")
          }}
        </button>
      </div>

      <div class="min-h-0 flex-1 overflow-y-auto rounded-lg border border-white/10 bg-white/5 p-4">
        <div v-if="testing" class="flex items-center gap-2 text-sm text-white/40">
          <div
            class="border-t-brand h-4 w-4 animate-spin rounded-full border-2 border-white/20"
          ></div>
          {{ $t("settings.llmProviders.test.waiting") }}
        </div>
        <div v-else-if="testError" class="text-sm whitespace-pre-wrap text-red-400">
          {{ testError }}
        </div>
        <div
          v-else-if="testResponse"
          class="text-sm leading-relaxed whitespace-pre-wrap text-white/80"
        >
          {{ testResponse }}
        </div>
        <div v-else class="text-sm text-white/30">
          {{ $t("settings.llmProviders.test.hint") }}
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onUnmounted, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Eye, EyeOff } from "@lucide/vue";
import { useLlmProvidersStore } from "@/stores/modules/llm-providers";
import { useUIStore } from "@/stores/modules/ui/ui";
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
import { llmPresets as presets, type LlmPreset } from "@/constants/llm-presets";
import { selectClass, SelectChevron, type ProviderPanel } from "./shared";

const props = defineProps<{ panel: Exclude<ProviderPanel, { kind: "image" }> }>();
const emit = defineEmits<{ close: []; saved: [id: string] }>();

const store = useLlmProvidersStore();
const uiStore = useUIStore();
const { t } = useI18n();

const inputClass =
  "focus:border-brand rounded-lg border border-white/20 bg-white/10 px-3 py-2 text-sm text-white transition-colors outline-none placeholder:text-white/20";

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
const invalidCodexVersion = computed(() => {
  if (editing.provider !== "codex") return false;
  const version = codexClientVersion.value.trim();
  return version !== "" && version.toLowerCase() !== "auto" && !/^\d+\.\d+\.\d+$/.test(version);
});

// 推理深度档位完全由模型声明的 think_efforts.valid_efforts 驱动：
// 列表非空时按其渲染档位；为空（思考常开、不可调档）或列表尚未加载时不显示
const reasoningEffortOptions = computed<string[]>(() => {
  if (!isOAuthProvider.value) return [];
  const info = availableModels.value.find((m) => m.id === editing.model);
  return info?.think_efforts?.valid_efforts ?? [];
});
const showReasoningEffort = computed(() => reasoningEffortOptions.value.length > 0);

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
watch([() => editing.provider, () => editing.model, reasoningEffortOptions], () => {
  if (isOAuthProvider.value && availableModels.value.length === 0) return;
  const options = isOAuthProvider.value ? reasoningEffortOptions.value : thinkingLevelOptions;
  if (
    options.length === 0 ||
    (editing.reasoning_effort && !options.includes(editing.reasoning_effort))
  ) {
    editing.reasoning_effort = null;
  }
});

function resetModelList() {
  modelRequestId++;
  loadingModels.value = false;
  availableModels.value = [];
  modelsMessage.value = "";
  modelsError.value = false;
}

function applyPreset(preset: LlmPreset) {
  editing.label = preset.label;
  editing.provider = preset.provider;
  editing.model = preset.model;
  editing.base_url = preset.base_url;
  lmstudioAutoFilled.value = false;
  kimicodeAutoFilled.value = false;
  resetModelList();
  if (preset.provider === "codex") {
    fetchProviderModels();
    refreshCodexStatus();
  }
}

// LM Studio 本质是 OpenAI 协议，这里只帮用户预填默认地址和假 key
function onProviderChange() {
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
  if (loadingModels.value || invalidCodexVersion.value) return;
  const requestId = ++modelRequestId;
  loadingModels.value = true;
  modelsMessage.value = "";
  modelsError.value = false;
  try {
    const version = editing.provider === "codex" ? codexClientVersion.value : undefined;
    const models = await listLlmModels({ ...editing }, version);
    if (requestId !== modelRequestId) return;
    availableModels.value = models;
    if (!models.some((model) => model.id === editing.model)) {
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
  if (props.panel.kind !== "test" || !testMessage.value.trim()) return;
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
