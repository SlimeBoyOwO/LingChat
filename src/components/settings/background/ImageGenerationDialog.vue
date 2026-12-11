<template>
  <Teleport to="body">
    <Transition name="modal" appear>
      <div
        v-if="ui.currentSettingsTab === 'background' && ui.showSettings"
        class="fixed inset-0 z-9999 flex items-center justify-center bg-black/40 p-4 backdrop-blur-sm"
        @click.self="close"
        @keydown.esc.stop.prevent="close"
      >
        <SettingsModalLayout :title="t('imageGeneration.title')" :busy="busy" @close="close">
          <template #icon><ImagePlus :size="22" /></template>
          <div class="space-y-4">
            <div
              class="flex flex-wrap items-center justify-between gap-3 border-b border-white/10 pb-4"
            >
              <div class="min-w-0">
                <p class="text-xs text-white/60">{{ t("imageGeneration.defaultProvider") }}</p>
                <p class="mt-1 text-sm break-words text-white">
                  {{ active?.label ?? t("imageGeneration.noProvider") }}
                  <span v-if="active?.settings.model" class="text-white/60">
                    · {{ active.settings.model }}</span
                  >
                </p>
              </div>
              <ToolActionButton :disabled="busy" @click="ui.openImageProviders()">{{
                t("imageGeneration.manage")
              }}</ToolActionButton>
            </div>
            <ToolField :label="t('imageGeneration.name')">
              <ToolInput v-model="name" :disabled="busy" />
            </ToolField>
            <ToolField :label="t('imageGeneration.referenceImage')">
              <input
                type="file"
                accept="image/png,image/jpeg,image/webp"
                class="glass-input mt-2"
                :disabled="busy"
                @change="loadReference"
              />
            </ToolField>
            <div
              v-if="referenceImage"
              class="flex items-center gap-3 rounded-xl border border-white/10 bg-white/5 p-3"
            >
              <img
                :src="referenceImage"
                :alt="t('imageGeneration.referenceImage')"
                class="h-20 w-32 rounded-lg object-contain"
              />
              <ToolActionButton :disabled="busy" @click="referenceImage = null">{{
                t("imageGeneration.removeReference")
              }}</ToolActionButton>
            </div>
            <ToolField
              :label="t(isNovelAi ? 'imageGeneration.positiveTags' : 'imageGeneration.prompt')"
              :hint="isNovelAi ? t('imageGeneration.tagsHint') : undefined"
            >
              <ToolTextarea
                v-model="prompt"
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
                :rows="3"
                :disabled="busy"
                :placeholder="t('imageGeneration.negativeTagsPlaceholder')"
              />
            </ToolField>
            <details v-if="isNovelAi">
              <summary class="cursor-pointer text-sm text-white/70 select-none">
                {{ t("imageGeneration.generationParameters") }}
              </summary>
              <div class="mt-3 grid grid-cols-2 gap-3">
                <ToolField :label="t('imageGeneration.width')">
                  <ToolInput
                    :model-value="paramOverrides.width ?? ''"
                    type="number"
                    :min="64"
                    :max="4096"
                    :step="64"
                    :disabled="busy"
                    @update:model-value="setParam('width', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.height')">
                  <ToolInput
                    :model-value="paramOverrides.height ?? ''"
                    type="number"
                    :min="64"
                    :max="4096"
                    :step="64"
                    :disabled="busy"
                    @update:model-value="setParam('height', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.steps')">
                  <ToolInput
                    :model-value="paramOverrides.steps ?? ''"
                    type="number"
                    :min="1"
                    :max="100"
                    :step="1"
                    :disabled="busy"
                    @update:model-value="setParam('steps', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.scale')">
                  <ToolInput
                    :model-value="paramOverrides.scale ?? ''"
                    type="number"
                    :min="0.1"
                    :max="100"
                    :step="0.1"
                    :disabled="busy"
                    @update:model-value="setParam('scale', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.sampler')">
                  <ToolInput
                    :model-value="paramOverrides.sampler ?? ''"
                    :disabled="busy"
                    @update:model-value="setParam('sampler', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.seed')">
                  <ToolInput
                    :model-value="paramOverrides.seed ?? ''"
                    type="number"
                    :min="0"
                    :max="4294967295"
                    :step="1"
                    :disabled="busy"
                    @update:model-value="setParam('seed', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.cfgRescale')">
                  <ToolInput
                    :model-value="paramOverrides.cfg_rescale ?? ''"
                    type="number"
                    :min="0"
                    :max="1"
                    :step="0.02"
                    :disabled="busy"
                    @update:model-value="setParam('cfg_rescale', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.skipCfgAboveSigma')">
                  <ToolInput
                    :model-value="paramOverrides.skip_cfg_above_sigma ?? ''"
                    type="number"
                    :min="0.1"
                    :max="100"
                    :step="0.1"
                    :disabled="busy"
                    @update:model-value="setParam('skip_cfg_above_sigma', $event)"
                  />
                </ToolField>
                <ToolField :label="t('imageGeneration.noiseSchedule')">
                  <ToolSelect
                    :model-value="paramOverrides.noise_schedule ?? ''"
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
                <ToolField :label="t('imageGeneration.smeaMode')">
                  <ToolSelect
                    :model-value="smeaMode"
                    :disabled="busy"
                    @update:model-value="setSmeaMode"
                  >
                    <option value="off">{{ t("imageGeneration.smeaOff") }}</option>
                    <option value="smea">SMEA</option>
                    <option value="dyn">SMEA DYN</option>
                  </ToolSelect>
                </ToolField>
                <ToolField v-if="referenceImage" :label="t('imageGeneration.strength')">
                  <ToolInput
                    :model-value="paramOverrides.strength ?? ''"
                    type="number"
                    :min="0"
                    :max="1"
                    :step="0.05"
                    :disabled="busy"
                    @update:model-value="setParam('strength', $event)"
                  />
                </ToolField>
                <ToolField v-if="referenceImage" :label="t('imageGeneration.noise')">
                  <ToolInput
                    :model-value="paramOverrides.noise ?? ''"
                    type="number"
                    :min="0"
                    :max="1"
                    :step="0.05"
                    :disabled="busy"
                    @update:model-value="setParam('noise', $event)"
                  />
                </ToolField>
              </div>
              <p class="mt-2 text-xs text-white/50">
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
            <p v-if="error" role="alert" class="text-sm text-red-300">{{ error }}</p>
            <div v-if="result" class="rounded-xl border border-white/10 bg-white/5 p-3">
              <img
                :src="convertFileSrc(result.path)"
                :alt="result.scene.scene_name"
                class="max-h-80 w-full rounded-lg object-contain"
              />
              <p class="mt-2 text-sm text-emerald-200">
                {{ t("imageGeneration.saved", { name: result.scene.scene_name }) }}
              </p>
            </div>
          </div>
          <template #footer>
            <div class="flex flex-wrap justify-end gap-3">
              <button
                class="btn-sm-primary rounded-full px-5 py-2.5 text-sm"
                :disabled="busy || !active || !prompt.trim()"
                @click="generate"
              >
                {{ busy ? t("imageGeneration.generating") : t("imageGeneration.generate") }}
              </button>
            </div>
          </template>
        </SettingsModalLayout>
      </div>
    </Transition>
  </Teleport>
</template>
<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { ImagePlus } from "@lucide/vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useI18n } from "vue-i18n";
import SettingsModalLayout from "@/components/ui/SettingsModalLayout.vue";
import ToolField from "@/components/settings/tools/fields/ToolField.vue";
import ToolInput from "@/components/settings/tools/fields/ToolInput.vue";
import ToolSelect from "@/components/settings/tools/fields/ToolSelect.vue";
import ToolTextarea from "@/components/settings/tools/fields/ToolTextarea.vue";
import ToolToggleRow from "@/components/settings/tools/ToolToggleRow.vue";
import ToolActionButton from "@/components/settings/tools/ToolActionButton.vue";
import {
  generateImage,
  type GeneratedImage,
  type NovelAiGenerationParameters,
} from "@/api/services/image-generation";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import { useUIStore } from "@/stores/modules/ui/ui";
const emit = defineEmits<{ close: []; generated: [result: GeneratedImage] }>();
const { t } = useI18n();
const ui = useUIStore();
const providers = useImageProvidersStore();
const active = computed(() => providers.active);
const isNovelAi = computed(() => active.value?.settings.provider === "novelai");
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
const smeaMode = computed(() => {
  const { sm, sm_dyn } = paramOverrides.value;
  if (sm == null) return "";
  return sm ? (sm_dyn ? "dyn" : "smea") : "off";
});
function setSmeaMode(value: string) {
  paramOverrides.value.sm = value ? value !== "off" : null;
  paramOverrides.value.sm_dyn = value === "dyn" ? true : value ? false : null;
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
