<template>
  <div class="stage-list">
    <div>
      <GlassRow
        :title="t('ui.toolCalls.embedding.cloudToggle')"
        :desc="t('ui.toolCalls.embedding.cloudToggleHint')"
      >
        <Toggle
          :checked="settings.embedding.cloud_enabled"
          @change="(value: boolean) => (settings.embedding.cloud_enabled = value)"
        />
      </GlassRow>
      <p
        v-if="settings.embedding.cloud_enabled"
        class="-mt-1.5 px-4 pb-3.5 text-xs leading-relaxed text-(--earned) md:px-5"
      >
        {{ t("ui.toolCalls.embedding.privacyNotice") }}
      </p>
    </div>

    <template v-if="settings.embedding.cloud_enabled">
      <GlassRow :title="t('ui.toolCalls.embedding.provider')">
        <select
          v-model="settings.embedding.provider"
          class="stage-field w-auto min-w-40 cursor-pointer py-2"
        >
          <option value="openai">{{ t("ui.toolCalls.embedding.providerOpenai") }}</option>
          <option value="gemini">{{ t("ui.toolCalls.embedding.providerGemini") }}</option>
        </select>
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.embedding.model')" stack>
        <input
          v-model="settings.embedding.model"
          type="text"
          :placeholder="t('ui.toolCalls.embedding.modelPlaceholder')"
          class="stage-field"
        />
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.embedding.baseUrl')" stack>
        <input
          v-model="settings.embedding.base_url"
          type="text"
          :placeholder="t('ui.toolCalls.embedding.baseUrlPlaceholder')"
          class="stage-field"
        />
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.embedding.apiKey')" stack>
        <input
          v-model="settings.embedding.api_key"
          type="password"
          autocomplete="off"
          class="stage-field"
        />
      </GlassRow>
      <GlassRow :title="t('ui.toolCalls.embedding.timeout')">
        <input
          v-model.number="settings.embedding.timeout_secs"
          type="number"
          min="5"
          max="300"
          step="5"
          class="stage-field w-28 py-2 text-center"
        />
      </GlassRow>
    </template>

    <div class="flex flex-wrap items-center gap-3 px-4 py-3.5 md:px-5">
      <button type="button" class="stage-btn" :disabled="testing" @click="runTest">
        <LoaderCircle v-if="testing" :size="15" class="animate-spin" />
        <Activity v-else :size="15" />
        {{ t("ui.toolCalls.embedding.test") }}
      </button>
      <button type="button" class="stage-btn" @click="runRebuild">
        <RefreshCw :size="15" />
        {{ t("ui.toolCalls.embedding.rebuild") }}
      </button>
      <p
        v-if="status.message"
        class="min-w-0 flex-1 basis-60 text-sm break-words"
        :style="{ color: status.color }"
      >
        {{ status.message }}
      </p>
    </div>

    <div v-if="warming" class="px-4 py-3.5 md:px-5">
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-(--track)">
        <div
          class="h-full bg-(--stage-accent) transition-all duration-300"
          :style="{ width: `${warmingPercent}%` }"
        ></div>
      </div>
      <p class="mt-2 text-xs text-(--muted)">
        {{
          t("ui.toolCalls.embedding.warmingProgress", {
            done: warming.done,
            total: warming.total,
            failed: warming.failed,
          })
        }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { Activity, LoaderCircle, RefreshCw } from "@lucide/vue";
import {
  rebuildEmbeddings,
  testEmbedding,
  type EmbeddingWarmingProgress,
  type ToolSettings,
} from "@/api/services/tool-settings";
import { useTransientStatus } from "@/composables/settings/useTransientStatus";
import { useToolSettingsStore } from "@/stores/modules/settings/tools";
import Toggle from "@/components/base/widget/Toggle.vue";
import GlassRow from "@/components/ui/GlassRow.vue";

const settings = defineModel<ToolSettings>({ required: true });
const { t } = useI18n();
const store = useToolSettingsStore();

const ERROR_COLOR = "var(--color-red-300)";
const testing = ref(false);
const { status, show: showStatus } = useTransientStatus(8000, "var(--improved)");
const warming = ref<EmbeddingWarmingProgress | null>(null);
const warmingPercent = computed(() => {
  const progress = warming.value;
  if (!progress || progress.total <= 0) return 0;
  return Math.min(100, Math.round((progress.done / progress.total) * 100));
});
let unlistenWarming: UnlistenFn | null = null;

async function runTest() {
  if (testing.value) return;
  testing.value = true;
  try {
    // 自检前先落盘，后端用的就是页面上的配置
    await store.saveDraft("memory");
    const result = await testEmbedding();
    showStatus(
      t("ui.toolCalls.embedding.testSuccess", {
        backend: result.backend,
        dimension: result.dimension,
        elapsed: result.elapsedMs,
      }),
    );
  } catch (error) {
    showStatus(t("ui.toolCalls.embedding.testFailed", { message: String(error) }), ERROR_COLOR);
  } finally {
    testing.value = false;
  }
}

async function runRebuild() {
  try {
    await store.saveDraft("memory");
    await rebuildEmbeddings();
    showStatus(t("ui.toolCalls.embedding.rebuildStarted"), "var(--cool)");
  } catch (error) {
    showStatus(t("ui.toolCalls.embedding.testFailed", { message: String(error) }), ERROR_COLOR);
  }
}

onMounted(async () => {
  try {
    unlistenWarming = await listen<EmbeddingWarmingProgress>("embedding:warming", (event) => {
      const payload = event.payload;
      warming.value = payload.finished ? null : payload;
      if (payload.finished) {
        showStatus(
          t("ui.toolCalls.embedding.warmingFinished", { failed: payload.failed }),
          payload.failed > 0 ? "var(--earned)" : "var(--improved)",
        );
      }
    });
  } catch (error) {
    console.warn("监听向量化预热事件失败:", error);
  }
});

onUnmounted(() => {
  unlistenWarming?.();
  unlistenWarming = null;
});
</script>
