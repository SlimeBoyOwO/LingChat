<template>
  <Teleport to="body">
    <Transition name="modal" appear>
      <div
        v-if="ui.currentSettingsTab === 'background' && ui.showSettings"
        class="fixed inset-0 z-9999 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xl"
        @click.self="close"
        @keydown.esc.stop.prevent="close"
      >
        <!-- 外壳复用成就手记/羁绊面板的玻璃手记样式：左索引右纸面 -->
        <section
          role="dialog"
          aria-modal="true"
          :aria-labelledby="titleId"
          class="journal-paper gen-dialog flex h-[85dvh] w-full max-w-6xl flex-col overflow-hidden rounded-2xl text-(--ink) shadow-2xl shadow-black/50"
          data-mode="glass"
          :style="accentStyle"
          @click.stop
        >
          <div class="flex min-h-0 flex-1 flex-col sm:flex-row">
            <aside
              class="gen-index min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] space-y-4 overflow-y-auto border-b border-(--rule) p-4 sm:w-[46%] sm:border-r sm:border-b-0 sm:p-6"
            >
              <div
                class="flex flex-wrap items-center justify-between gap-3 border-b border-(--rule) pb-4"
              >
                <div class="min-w-0">
                  <p class="text-xs text-(--muted)">{{ t("imageGeneration.defaultProvider") }}</p>
                  <p class="mt-1 text-sm break-words text-(--ink)">
                    {{ active?.label ?? t("imageGeneration.noProvider") }}
                    <span v-if="active?.settings.model" class="text-(--muted)">
                      · {{ active.settings.model }}</span
                    >
                  </p>
                </div>
                <button
                  type="button"
                  class="stage-btn"
                  :disabled="busy"
                  @click="ui.openImageProviders()"
                >
                  {{ t("imageGeneration.manage") }}
                </button>
              </div>
              <ToolField :label="t('imageGeneration.name')">
                <ToolInput v-model="name" class="stage-field" :disabled="busy" />
              </ToolField>
              <ToolField
                :label="t('imageGeneration.referenceImage')"
                :hint="t('imageGeneration.referenceHint')"
              >
                <input
                  type="file"
                  accept="image/png,image/jpeg,image/webp"
                  class="stage-field mt-2 file:mr-3 file:cursor-pointer file:rounded-md file:border-0 file:bg-white/10 file:px-3 file:py-1 file:text-sm file:text-(--ink)"
                  :disabled="busy"
                  @change="loadReference"
                />
              </ToolField>
              <div v-if="referenceImage" class="stage-card flex items-center gap-3 p-3">
                <img
                  :src="referenceImage"
                  :alt="t('imageGeneration.referenceImage')"
                  class="h-20 w-32 rounded-lg object-contain"
                />
                <button
                  type="button"
                  class="stage-btn"
                  :disabled="busy"
                  @click="referenceImage = null"
                >
                  {{ t("imageGeneration.removeReference") }}
                </button>
              </div>
              <ToolField
                :label="t(isNovelAi ? 'imageGeneration.positiveTags' : 'imageGeneration.prompt')"
                :hint="isNovelAi ? t('imageGeneration.tagsHint') : undefined"
              >
                <ToolTextarea
                  v-model="prompt"
                  class="stage-field"
                  :rows="4"
                  :disabled="busy"
                  :placeholder="
                    t(isNovelAi ? 'imageGeneration.positiveTagsHint' : 'imageGeneration.promptHint')
                  "
                />
              </ToolField>
              <ToolField
                v-if="isNovelAi"
                :label="t('imageGeneration.negativeTags')"
                :hint="t('imageGeneration.negativeTagsHint')"
              >
                <ToolTextarea
                  v-model="negativePrompt"
                  class="stage-field"
                  :rows="3"
                  :disabled="busy"
                  :placeholder="t('imageGeneration.negativeTagsPlaceholder')"
                />
              </ToolField>
              <details v-if="isNovelAi" open>
                <summary class="stage-caption cursor-pointer select-none">
                  {{ t("imageGeneration.generationParameters") }}
                </summary>
                <div class="mt-3 grid grid-cols-1 gap-4 xl:grid-cols-2">
                  <ToolField
                    :label="t('imageGeneration.width')"
                    :hint="t('imageGeneration.widthHint')"
                  >
                    <ToolInput
                      :model-value="paramOverrides.width ?? ''"
                      class="stage-field"
                      type="number"
                      :min="64"
                      :max="4096"
                      :step="64"
                      :disabled="busy"
                      @update:model-value="setParam('width', $event)"
                    />
                  </ToolField>
                  <ToolField
                    :label="t('imageGeneration.height')"
                    :hint="t('imageGeneration.heightHint')"
                  >
                    <ToolInput
                      :model-value="paramOverrides.height ?? ''"
                      class="stage-field"
                      type="number"
                      :min="64"
                      :max="4096"
                      :step="64"
                      :disabled="busy"
                      @update:model-value="setParam('height', $event)"
                    />
                  </ToolField>
                  <ToolParamSlider
                    :label="t('imageGeneration.steps')"
                    :model-value="paramOverrides.steps ?? null"
                    :fallback="defaults.steps"
                    :min="1"
                    :max="50"
                    :step="1"
                    :hint="t('imageGeneration.stepsHint')"
                    :disabled="busy"
                    @update:model-value="paramOverrides.steps = $event"
                  />
                  <ToolParamSlider
                    :label="t('imageGeneration.scale')"
                    :model-value="paramOverrides.scale ?? null"
                    :fallback="defaults.scale"
                    :min="1"
                    :max="20"
                    :step="0.5"
                    :hint="t('imageGeneration.scaleHint')"
                    :disabled="busy"
                    @update:model-value="paramOverrides.scale = $event"
                  />
                  <ToolField
                    :label="t('imageGeneration.sampler')"
                    :hint="t('imageGeneration.samplerHint')"
                  >
                    <ToolSelect
                      :model-value="samplerSelect"
                      class="stage-field"
                      :disabled="busy"
                      @update:model-value="setSampler"
                    >
                      <option value="">{{ t("imageGeneration.followDefault") }}</option>
                      <option v-for="s in SAMPLERS" :key="s" :value="s">{{ s }}</option>
                      <option value="__custom">{{ t("imageGeneration.samplerCustom") }}</option>
                    </ToolSelect>
                    <ToolInput
                      v-if="samplerCustom"
                      :model-value="paramOverrides.sampler ?? ''"
                      class="stage-field mt-2"
                      :disabled="busy"
                      :placeholder="t('imageGeneration.samplerCustomPlaceholder')"
                      @update:model-value="setParam('sampler', $event)"
                    />
                  </ToolField>
                  <ToolField
                    :label="t('imageGeneration.seed')"
                    :hint="t('imageGeneration.seedHint')"
                  >
                    <div class="mt-2 flex gap-2">
                      <ToolInput
                        class="stage-field min-w-0 flex-1"
                        :model-value="paramOverrides.seed ?? ''"
                        type="number"
                        :min="0"
                        :max="4294967295"
                        :step="1"
                        :disabled="busy"
                        @update:model-value="setParam('seed', $event)"
                      />
                      <button
                        type="button"
                        class="stage-btn shrink-0"
                        :disabled="busy"
                        @click="randomSeed"
                      >
                        {{ t("imageGeneration.randomSeed") }}
                      </button>
                    </div>
                  </ToolField>
                  <ToolParamSlider
                    :label="t('imageGeneration.cfgRescale')"
                    :model-value="paramOverrides.cfg_rescale ?? null"
                    :fallback="defaults.cfg_rescale"
                    :min="0"
                    :max="1"
                    :step="0.05"
                    :hint="t('imageGeneration.cfgRescaleHint')"
                    :disabled="busy"
                    @update:model-value="paramOverrides.cfg_rescale = $event"
                  />
                  <ToolParamSlider
                    :label="t('imageGeneration.skipCfgAboveSigma')"
                    :model-value="paramOverrides.skip_cfg_above_sigma ?? null"
                    :fallback="0"
                    :min="0"
                    :max="60"
                    :step="1"
                    :hint="t('imageGeneration.skipCfgHint')"
                    :disabled="busy"
                    @update:model-value="setSigma"
                  />
                  <ToolField
                    :label="t('imageGeneration.noiseSchedule')"
                    :hint="t('imageGeneration.noiseScheduleHint')"
                  >
                    <ToolSelect
                      :model-value="paramOverrides.noise_schedule ?? ''"
                      class="stage-field"
                      :disabled="busy"
                      @update:model-value="setParam('noise_schedule', $event)"
                    >
                      <option value="">{{ t("imageGeneration.noiseScheduleAuto") }}</option>
                      <option value="native">native</option>
                      <option value="karras">karras</option>
                      <option value="exponential">exponential</option>
                      <option value="polyexponential">polyexponential</option>
                    </ToolSelect>
                  </ToolField>
                  <div class="block">
                    <span class="text-sm font-medium text-(--ink)">{{
                      t("imageGeneration.smeaMode")
                    }}</span>
                    <div class="stage-segment mt-2">
                      <button
                        v-for="opt in SMEA_OPTIONS"
                        :key="opt.value"
                        type="button"
                        :aria-pressed="smeaChoice === opt.value"
                        :disabled="busy"
                        @click="setSmeaChoice(opt.value)"
                      >
                        {{
                          opt.value === "default" ? t("imageGeneration.followDefault") : opt.label
                        }}
                      </button>
                    </div>
                    <p class="mt-1 text-xs leading-relaxed text-(--muted)">
                      {{ t("imageGeneration.smeaHint") }}
                    </p>
                  </div>
                  <ToolParamSlider
                    v-if="referenceImage"
                    :label="t('imageGeneration.strength')"
                    :model-value="paramOverrides.strength ?? null"
                    :fallback="defaults.strength"
                    :min="0"
                    :max="1"
                    :step="0.05"
                    :hint="t('imageGeneration.strengthHint')"
                    :disabled="busy"
                    @update:model-value="paramOverrides.strength = $event"
                  />
                  <ToolParamSlider
                    v-if="referenceImage"
                    :label="t('imageGeneration.noise')"
                    :model-value="paramOverrides.noise ?? null"
                    :fallback="defaults.noise"
                    :min="0"
                    :max="1"
                    :step="0.05"
                    :hint="t('imageGeneration.noiseHint')"
                    :disabled="busy"
                    @update:model-value="paramOverrides.noise = $event"
                  />
                </div>
                <p class="mt-2 text-xs text-(--muted)">
                  {{ t("imageGeneration.generationParametersHint") }}
                </p>
              </details>
              <ToolToggleRow
                :checked="applyBackground"
                :label="t('imageGeneration.applyBackground')"
                :disabled="busy"
                variant="bare"
                @change="applyBackground = $event"
              />
            </aside>
            <div
              class="gen-main relative flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto p-4 sm:p-6"
            >
              <header
                class="relative flex items-center gap-3 border-b border-(--rule) pb-2 after:absolute after:-bottom-px after:left-0 after:w-[42px] after:border-b-2 after:border-(--stage-accent)"
              >
                <ImagePlus :size="19" class="shrink-0 text-(--stage-accent)" />
                <h2 :id="titleId" class="m-0 min-w-0 flex-1 text-lg font-bold">
                  {{ t("imageGeneration.title") }}
                </h2>
                <button
                  type="button"
                  class="stage-icon-btn"
                  :aria-label="t('common.close')"
                  :disabled="busy"
                  @click="close"
                >
                  <X :size="18" />
                </button>
              </header>
              <p class="mt-3 text-sm leading-relaxed text-(--muted)">
                {{ t("imageGeneration.previewDesc") }}
              </p>
              <div class="mt-4 flex min-h-0 flex-1 flex-col items-center justify-center">
                <template v-if="busy">
                  <div
                    class="h-10 w-10 animate-spin rounded-full border-2 border-(--track) border-t-(--stage-accent)"
                  ></div>
                  <p class="mt-3 text-sm text-(--muted)">{{ t("imageGeneration.generating") }}</p>
                  <p class="mt-1 text-xs text-(--muted)">
                    {{ t("imageGeneration.progressHint") }}
                  </p>
                </template>
                <img
                  v-else-if="result"
                  :src="convertFileSrc(result.path)"
                  :alt="result.scene.scene_name"
                  class="max-h-[56dvh] w-full rounded-xl object-contain shadow-xl shadow-black/40"
                />
                <template v-else>
                  <ImagePlus :size="36" class="text-(--pencil)" />
                  <p class="mt-3 max-w-64 text-center text-xs leading-relaxed text-(--muted)">
                    {{ t("imageGeneration.previewEmpty") }}
                  </p>
                </template>
              </div>
              <p v-if="result" class="mt-3 text-sm text-(--improved)">
                {{ t("imageGeneration.saved", { name: result.scene.scene_name }) }}
              </p>
              <p v-if="error" role="alert" class="mt-3 text-sm text-(--troubled)">{{ error }}</p>
            </div>
          </div>
          <footer class="shrink-0 border-t border-(--rule) p-4">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <p class="text-xs text-(--muted)">{{ t("imageGeneration.footerHint") }}</p>
              <button
                type="button"
                class="stage-btn-primary"
                :disabled="busy || !active || !prompt.trim()"
                @click="generate"
              >
                {{ busy ? t("imageGeneration.generating") : t("imageGeneration.generate") }}
              </button>
            </div>
          </footer>
        </section>
      </div>
    </Transition>
  </Teleport>
</template>
<script setup lang="ts">
import { computed, onMounted, ref, useId, watch } from "vue";
import { ImagePlus, X } from "@lucide/vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import ToolField from "@/components/settings/tools/fields/ToolField.vue";
import ToolInput from "@/components/settings/tools/fields/ToolInput.vue";
import ToolParamSlider from "@/components/settings/tools/fields/ToolParamSlider.vue";
import ToolSelect from "@/components/settings/tools/fields/ToolSelect.vue";
import ToolTextarea from "@/components/settings/tools/fields/ToolTextarea.vue";
import ToolToggleRow from "@/components/settings/tools/ToolToggleRow.vue";
import {
  generateImage,
  type GeneratedImage,
  type NovelAiGenerationParameters,
} from "@/api/services/image-generation";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useSettingsStore } from "@/stores/modules/settings";
import { resolveAccent } from "@/composables/app/useAccentColor";
const emit = defineEmits<{ close: []; generated: [result: GeneratedImage] }>();
const { t } = useI18n();
const ui = useUIStore();
const providers = useImageProvidersStore();
const settings = useSettingsStore();
const titleId = useId();
// 与手记一致：面板内强调色跟随全局主题色
const accentStyle = computed(() => {
  const accent = resolveAccent(settings.display.accentColor || undefined);
  return {
    "--rose": accent.color,
    "--accent-color": accent.color,
    "--accent-color-end": accent.end,
    "--accent-on": accent.on,
    "--stage-accent": accent.color,
    "--stage-on-accent": accent.on,
  };
});
const active = computed(() => providers.active);
const isNovelAi = computed(() => active.value?.settings.provider === "novelai");
const defaults = computed(
  () =>
    active.value?.settings.novelai ?? {
      steps: 28,
      scale: 5,
      cfg_rescale: 0,
      strength: 0.7,
      noise: 0,
    },
);
const negativeOverride = ref<string | null>(null);
const negativePrompt = computed({
  get: () => negativeOverride.value ?? active.value?.settings.novelai.negative_prompt ?? "",
  set: (value: string) => {
    negativeOverride.value = value;
  },
});
watch(
  () => active.value?.id,
  () => {
    negativeOverride.value = null;
    paramOverrides.value = {};
    samplerCustom.value = false;
    smeaChoice.value = "default";
  },
);
const paramOverrides = ref<NovelAiGenerationParameters>({});
function setParam(key: keyof NovelAiGenerationParameters, value: string | number) {
  const numeric = typeof value === "number" && Number.isFinite(value) ? value : null;
  switch (key) {
    case "sampler":
      paramOverrides.value.sampler = typeof value === "string" && value.trim() ? value : null;
      break;
    case "width":
      paramOverrides.value.width = numeric;
      break;
    case "height":
      paramOverrides.value.height = numeric;
      break;
    case "steps":
      paramOverrides.value.steps = numeric;
      break;
    case "scale":
      paramOverrides.value.scale = numeric;
      break;
    case "seed":
      paramOverrides.value.seed = numeric;
      break;
    case "cfg_rescale":
      paramOverrides.value.cfg_rescale = numeric;
      break;
    case "skip_cfg_above_sigma":
      paramOverrides.value.skip_cfg_above_sigma = numeric;
      break;
    case "strength":
      paramOverrides.value.strength = numeric;
      break;
    case "noise":
      paramOverrides.value.noise = numeric;
      break;
    case "noise_schedule":
      paramOverrides.value.noise_schedule =
        typeof value === "string" && value.trim() ? value.trim() : null;
      break;
  }
}
// 官方当前模型常用采样器；其余编号走自定义输入。
const SAMPLERS = [
  "k_euler_ancestral",
  "k_euler",
  "k_dpmpp_2m",
  "k_dpmpp_2s_ancestral",
  "k_dpmpp_sde",
  "k_dpmpp_2m_sde",
];
const samplerCustom = ref(false);
const samplerSelect = computed(() => {
  const value = paramOverrides.value.sampler;
  if (!value) return "";
  return SAMPLERS.includes(value) ? value : "__custom";
});
function setSampler(value: string) {
  if (value === "__custom") {
    samplerCustom.value = true;
    return;
  }
  samplerCustom.value = false;
  setParam("sampler", value);
}
watch(samplerSelect, (value) => {
  if (value === "__custom") samplerCustom.value = true;
});
function randomSeed() {
  paramOverrides.value.seed = Math.floor(Math.random() * 4294967296);
}
// CFG 延迟滑条以 0 表示关闭，发送时省略该键。
function setSigma(value: number | null) {
  paramOverrides.value.skip_cfg_above_sigma = value == null || value <= 0 ? null : value;
}
const SMEA_OPTIONS = [
  { value: "default", label: "" },
  { value: "off", label: "Off" },
  { value: "smea", label: "SMEA" },
  { value: "dyn", label: "SMEA DYN" },
];
const smeaChoice = ref("default");
function setSmeaChoice(value: string) {
  smeaChoice.value = value;
  if (value === "default") {
    paramOverrides.value.sm = null;
    paramOverrides.value.sm_dyn = null;
  } else {
    paramOverrides.value.sm = value !== "off";
    paramOverrides.value.sm_dyn = value === "dyn";
  }
}
function generationParameters(): NovelAiGenerationParameters | undefined {
  if (!isNovelAi.value) return undefined;
  const parameters: NovelAiGenerationParameters = {};
  for (const key of [
    "width",
    "height",
    "steps",
    "scale",
    "seed",
    "cfg_rescale",
    "skip_cfg_above_sigma",
    "strength",
    "noise",
  ] as const) {
    const value = paramOverrides.value[key];
    if (typeof value === "number") parameters[key] = value;
  }
  const sampler = paramOverrides.value.sampler?.trim();
  if (sampler) parameters.sampler = sampler;
  const noiseSchedule = paramOverrides.value.noise_schedule?.trim();
  if (noiseSchedule) parameters.noise_schedule = noiseSchedule;
  if (typeof paramOverrides.value.sm === "boolean") parameters.sm = paramOverrides.value.sm;
  if (typeof paramOverrides.value.sm_dyn === "boolean")
    parameters.sm_dyn = paramOverrides.value.sm_dyn;
  return Object.keys(parameters).length ? parameters : undefined;
}
const name = ref("");
const prompt = ref("");
const applyBackground = ref(false);
const result = ref<GeneratedImage | null>(null);
const error = ref("");
const busy = ref(false);
const referenceImage = ref<string | null>(null);
function close() {
  if (!busy.value) emit("close");
}
async function loadReference(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  if (file.size > 24 * 1024 * 1024) {
    error.value = t("imageGeneration.referenceTooLarge");
    input.value = "";
    return;
  }
  try {
    referenceImage.value = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = () => reject(new Error(t("imageGeneration.referenceReadFailed")));
      reader.readAsDataURL(file);
    });
    error.value = "";
  } catch (cause) {
    error.value = String(cause);
  }
  input.value = "";
}
onMounted(async () => {
  try {
    await providers.load();
  } catch (cause) {
    error.value = String(cause);
  }
});
async function generate() {
  if (!active.value || busy.value) return;
  busy.value = true;
  error.value = "";
  result.value = null;
  try {
    result.value = await generateImage(
      prompt.value.trim(),
      name.value.trim(),
      applyBackground.value,
      referenceImage.value,
      isNovelAi.value ? negativeOverride.value : null,
      active.value.id,
      generationParameters(),
    );
    emit("generated", result.value);
  } catch (cause) {
    error.value = String(cause);
  } finally {
    busy.value = false;
  }
}
</script>
<style scoped>
/* 左栏索引纸：半透明深色底加自身磨砂，避免背后界面亮块穿透 */
.gen-index {
  background: rgba(13, 16, 24, 0.55);
  backdrop-filter: blur(24px);
  -webkit-backdrop-filter: blur(24px);
}
.gen-main {
  background: rgba(13, 16, 24, 0.3);
}
/* 手记玻璃变量下的字段配色统一：标签、提示与开关文字 */
.gen-dialog :deep(.text-brand) {
  color: var(--ink);
}
.gen-dialog :deep(.text-gray-400),
.gen-dialog :deep(.text-gray-300) {
  color: var(--muted);
}
.gen-dialog :deep(:focus-visible) {
  outline: 2px solid var(--binding);
  outline-offset: 2px;
}
</style>
