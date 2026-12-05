<template>
  <div class="space-y-4">
    <p class="px-1 text-xs leading-relaxed text-(--muted)">{{ t("ui.toolCalls.mediaHint") }}</p>
    <p
      class="rounded-xl border border-(--stage-accent)/30 bg-(--stage-accent)/10 px-4 py-3 text-xs leading-relaxed"
    >
      {{ t("ui.toolCalls.mediaVisionModelHint") }}
    </p>

    <div class="stage-list">
      <GlassRow :title="t('ui.toolCalls.mediaImages')">
        <Toggle
          :checked="settings.media_file.image_enabled"
          @change="(value: boolean) => (settings.media_file.image_enabled = value)"
        />
      </GlassRow>
      <div>
        <GlassRow :title="t('ui.toolCalls.mediaVideos')">
          <Toggle
            :checked="settings.media_file.video_enabled"
            @change="(value: boolean) => (settings.media_file.video_enabled = value)"
          />
        </GlassRow>
        <p
          v-if="settings.media_file.video_enabled"
          class="-mt-1.5 px-4 pb-3.5 text-xs leading-relaxed text-(--earned) md:px-5"
        >
          {{ t("ui.toolCalls.mediaVideoCompatibility") }}
        </p>
      </div>
      <GlassRow :title="t('ui.toolCalls.mediaMaxFileMb')">
        <input
          v-model.number="settings.media_file.max_file_mb"
          type="number"
          min="1"
          max="100"
          step="1"
          class="stage-field w-28 py-2 text-center"
        />
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.mediaOutputTokens')">
        <input
          v-model.number="settings.media_file.max_output_tokens"
          type="number"
          min="128"
          max="4096"
          step="128"
          class="stage-field w-28 py-2 text-center"
        />
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.mediaImageMaxEdge')">
        <input
          v-model.number="settings.media_file.image_max_edge"
          type="number"
          min="512"
          max="4096"
          step="128"
          class="stage-field w-28 py-2 text-center"
          :disabled="!settings.media_file.image_enabled"
        />
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.mediaJpegQuality')">
        <input
          v-model.number="settings.media_file.jpeg_quality"
          type="number"
          min="50"
          max="95"
          step="1"
          class="stage-field w-28 py-2 text-center"
          :disabled="!settings.media_file.image_enabled"
        />
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.mediaDefaultPrompt')" stack>
        <textarea
          v-model="settings.media_file.default_prompt"
          rows="3"
          class="stage-field resize-y"
        ></textarea>
      </GlassRow>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import type { ToolSettings } from "@/api/services/tool-settings";
import Toggle from "@/components/base/widget/Toggle.vue";
import GlassRow from "@/components/ui/GlassRow.vue";

const settings = defineModel<ToolSettings>({ required: true });
const { t } = useI18n();
</script>
