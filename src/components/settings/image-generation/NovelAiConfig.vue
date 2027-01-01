<template>
  <template v-if="!advanced">
    <GlassRow :title="t('imageGeneration.novelaiToken')" stack>
      <input
        :value="modelValue.api_key"
        type="password"
        autocomplete="off"
        class="stage-field"
        :disabled="disabled"
        @input="update('api_key', fieldValue($event))"
      />
    </GlassRow>
    <GlassRow :title="t('imageGeneration.baseUrl')" stack>
      <input
        :value="modelValue.base_url"
        type="text"
        class="stage-field"
        :placeholder="t('imageGeneration.novelaiDefaultUrl')"
        :disabled="disabled"
        @input="update('base_url', fieldValue($event))"
      />
    </GlassRow>
    <GlassRow
      :title="t('imageGeneration.negativeTags')"
      :desc="t('imageGeneration.negativeTagsHint')"
      stack
    >
      <textarea
        :value="modelValue.negative_prompt"
        rows="3"
        class="stage-field resize-y"
        :disabled="disabled"
        :placeholder="t('imageGeneration.negativeTagsPlaceholder')"
        @input="update('negative_prompt', fieldValue($event))"
      ></textarea>
    </GlassRow>
  </template>
  <template v-else>
    <GlassRow
      v-for="field in numericFields"
      :key="field.key"
      :title="t('imageGeneration.' + field.label)"
    >
      <input
        :value="modelValue[field.key]"
        type="number"
        class="stage-field w-32 py-2"
        :disabled="disabled"
        :min="field.min"
        :max="field.max"
        :step="field.step"
        @input="update(field.key, Number(fieldValue($event)))"
      />
    </GlassRow>
    <GlassRow :title="t('imageGeneration.sampler')">
      <input
        :value="modelValue.sampler"
        type="text"
        class="stage-field w-56 py-2"
        :disabled="disabled"
        @input="update('sampler', fieldValue($event))"
      />
    </GlassRow>
    <GlassRow :title="t('imageGeneration.seed')">
      <input
        :value="modelValue.seed ?? ''"
        type="number"
        min="0"
        max="4294967295"
        class="stage-field w-44 py-2"
        :disabled="disabled"
        @input="updateSeed(fieldValue($event))"
      />
    </GlassRow>
    <GlassRow :title="t('imageGeneration.cfgRescale')">
      <input
        :value="modelValue.cfg_rescale"
        type="number"
        min="0"
        max="1"
        step="0.02"
        class="stage-field w-32 py-2"
        :disabled="disabled"
        @input="update('cfg_rescale', Number(fieldValue($event)))"
      />
    </GlassRow>
    <GlassRow :title="t('imageGeneration.skipCfgAboveSigma')">
      <input
        :value="modelValue.skip_cfg_above_sigma ?? ''"
        type="number"
        min="0.1"
        max="100"
        step="0.1"
        class="stage-field w-32 py-2"
        :disabled="disabled"
        @input="updateSigma(fieldValue($event))"
      />
    </GlassRow>
    <GlassRow :title="t('imageGeneration.noiseSchedule')">
      <select
        :value="modelValue.noise_schedule"
        class="stage-field w-44 cursor-pointer py-2"
        :disabled="disabled"
        @change="update('noise_schedule', fieldValue($event))"
      >
        <option value="">{{ t("imageGeneration.noiseScheduleAuto") }}</option>
        <option value="native">native</option>
        <option value="karras">karras</option>
        <option value="exponential">exponential</option>
        <option value="polyexponential">polyexponential</option>
      </select>
    </GlassRow>
    <GlassRow :title="t('imageGeneration.smeaMode')">
      <select
        :value="modelValue.sm ? (modelValue.sm_dyn ? 'dyn' : 'smea') : 'off'"
        class="stage-field w-44 cursor-pointer py-2"
        :disabled="disabled"
        @change="updateSmea(fieldValue($event))"
      >
        <option value="off">{{ t("imageGeneration.smeaOff") }}</option>
        <option value="smea">SMEA</option>
        <option value="dyn">SMEA DYN</option>
      </select>
    </GlassRow>
    <GlassRow :title="t('imageGeneration.transport')">
      <select
        :value="modelValue.transport"
        class="stage-field w-44 cursor-pointer py-2"
        :disabled="disabled"
        @change="update('transport', fieldValue($event) as NovelAiSettings['transport'])"
      >
        <option value="auto">{{ t("imageGeneration.transportAuto") }}</option>
        <option value="json">JSON / ZIP</option>
        <option value="sse">SSE</option>
      </select>
    </GlassRow>
    <GlassRow :title="t('imageGeneration.referenceType')">
      <select
        :value="modelValue.reference_type"
        class="stage-field w-56 cursor-pointer py-2"
        :disabled="disabled"
        @change="update('reference_type', fieldValue($event) as NovelAiSettings['reference_type'])"
      >
        <option value="character&style">
          {{ t("imageGeneration.referenceCharacterStyle") }}
        </option>
        <option value="character">{{ t("imageGeneration.referenceCharacter") }}</option>
      </select>
    </GlassRow>
    <GlassRow :title="t('imageGeneration.frontendUrl')" stack>
      <input
        :value="modelValue.frontend_url"
        type="text"
        class="stage-field"
        :disabled="disabled"
        :placeholder="t('imageGeneration.novelaiDefaultUrl')"
        @input="update('frontend_url', fieldValue($event))"
      />
    </GlassRow>
    <GlassRow :title="t('imageGeneration.parametersJson')" stack>
      <textarea
        :value="modelValue.parameters_json"
        rows="4"
        spellcheck="false"
        class="stage-field resize-y font-mono"
        :disabled="disabled"
        @input="update('parameters_json', fieldValue($event))"
      ></textarea>
    </GlassRow>
  </template>
</template>
<script setup lang="ts">
import { useI18n } from "vue-i18n";
import type { NovelAiSettings } from "@/api/services/image-generation";
import GlassRow from "@/components/ui/GlassRow.vue";

/** NovelAI 专属设置，以设置行形式插入外层列表；advanced 时渲染高级参数 */
const props = defineProps<{
  modelValue: NovelAiSettings;
  advanced?: boolean;
  disabled?: boolean;
}>();
const emit = defineEmits<{ "update:modelValue": [value: NovelAiSettings] }>();
const { t } = useI18n();
const numericFields = [
  { key: "width", label: "width", min: 64, max: 4096, step: 64 },
  { key: "height", label: "height", min: 64, max: 4096, step: 64 },
  { key: "steps", label: "steps", min: 1, max: 100, step: 1 },
  { key: "scale", label: "scale", min: 0.1, max: 100, step: 0.1 },
  { key: "strength", label: "strength", min: 0, max: 1, step: 0.05 },
  { key: "noise", label: "noise", min: 0, max: 1, step: 0.05 },
  { key: "reference_strength", label: "referenceStrength", min: 0, max: 5, step: 0.05 },
  { key: "reference_fidelity", label: "referenceFidelity", min: 0, max: 1, step: 0.05 },
] as const;
const fieldValue = (event: Event) =>
  (event.target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement).value;
function update<K extends keyof NovelAiSettings>(key: K, value: NovelAiSettings[K]) {
  emit("update:modelValue", { ...props.modelValue, [key]: value });
}
function updateSeed(value: string) {
  update("seed", value.trim() ? Number(value) : null);
}
function updateSigma(value: string) {
  update("skip_cfg_above_sigma", value.trim() ? Number(value) : null);
}
function updateSmea(value: string) {
  emit("update:modelValue", {
    ...props.modelValue,
    sm: value !== "off",
    sm_dyn: value === "dyn",
  });
}
</script>
