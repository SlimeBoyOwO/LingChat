<template>
  <div class="stage-list">
    <GlassRow :title="t('ui.toolCalls.enableWebSearch')">
      <Toggle
        :checked="settings.web_search.enabled"
        @change="(value: boolean) => (settings.web_search.enabled = value)"
      />
    </GlassRow>

    <GlassRow :title="t('ui.toolCalls.provider')">
      <select
        v-model="settings.web_search.provider"
        class="stage-field w-auto min-w-48 cursor-pointer py-2"
      >
        <option value="keenable">{{ t("ui.toolCalls.providerKeenable") }}</option>
        <option value="kimi">Kimi /search</option>
        <option value="bocha">BoCha 博查</option>
        <option value="deepseek">{{ t("ui.toolCalls.providerDeepSeek") }}</option>
        <option value="tavily">Tavily</option>
        <option value="codex">{{ t("ui.toolCalls.providerCodex") }}</option>
        <option value="minimax">{{ t("ui.toolCalls.providerMiniMax") }}</option>
        <option value="custom">{{ t("ui.toolCalls.providerCustom") }}</option>
      </select>
    </GlassRow>

    <GlassRow :title="t('ui.toolCalls.apiKey')" :desc="providerHint" stack>
      <p v-if="settings.web_search.provider === 'codex'" class="text-sm text-(--muted)">
        {{ t("ui.toolCalls.codexHint") }}
      </p>
      <input
        v-else
        v-model="searchApiKey"
        type="password"
        autocomplete="off"
        :placeholder="apiKeyPlaceholder"
        class="stage-field"
      />
    </GlassRow>

    <GlassRow
      v-if="settings.web_search.provider === 'custom'"
      :title="t('ui.toolCalls.baseUrl')"
      :desc="t('ui.toolCalls.customHint')"
      stack
    >
      <input
        v-model="settings.web_search.base_url"
        type="text"
        placeholder="https://api.kimi.com/coding/v1/search"
        class="stage-field"
      />
    </GlassRow>

    <GlassRow :title="t('ui.toolCalls.maxResults')">
      <input
        v-model.number="settings.web_search.max_results"
        type="number"
        min="1"
        max="20"
        step="1"
        class="stage-field w-28 py-2 text-center"
      />
    </GlassRow>

    <GlassRow :title="t('ui.toolCalls.hideSearchResults')">
      <Toggle
        :checked="settings.web_search.hide_search_results"
        @change="(value: boolean) => (settings.web_search.hide_search_results = value)"
      />
    </GlassRow>

    <div>
      <GlassRow :title="t('ui.toolCalls.proxyEnable')">
        <Toggle
          :checked="settings.web_search.proxy_enabled"
          @change="(value: boolean) => (settings.web_search.proxy_enabled = value)"
        />
      </GlassRow>
      <div
        v-if="android || settings.web_search.proxy_enabled"
        class="-mt-1.5 space-y-2 px-4 pb-3.5 md:px-5"
      >
        <p v-if="android" class="text-xs leading-relaxed text-(--earned)">
          {{ t("ui.toolCalls.androidProxyHint") }}
        </p>
        <input
          v-if="settings.web_search.proxy_enabled"
          v-model="settings.web_search.proxy_addr"
          type="text"
          placeholder="http://127.0.0.1:10808"
          class="stage-field"
        />
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-3 px-4 py-3.5 md:px-5">
      <button type="button" class="stage-btn" :disabled="testing" @click="runTest">
        <LoaderCircle v-if="testing" :size="15" class="animate-spin" />
        <Search v-else :size="15" />
        {{ t("ui.toolCalls.test") }}
      </button>
      <p
        v-if="status.message"
        class="min-w-0 flex-1 basis-60 text-sm break-words"
        :style="{ color: status.color }"
      >
        {{ status.message }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { LoaderCircle, Search } from "@lucide/vue";
import { testWebSearch, type ToolSettings } from "@/api/services/tool-settings";
import { useTransientStatus } from "@/composables/settings/useTransientStatus";
import { useToolSettingsStore } from "@/stores/modules/settings/tools";
import { isAndroid } from "@/utils/platform";
import Toggle from "@/components/base/widget/Toggle.vue";
import GlassRow from "@/components/ui/GlassRow.vue";

const settings = defineModel<ToolSettings>({ required: true });
const { t } = useI18n();
const store = useToolSettingsStore();
const android = isAndroid();
const testing = ref(false);
const { status, show: showStatus } = useTransientStatus(5000, "var(--improved)");
const apiKeyField = computed(() =>
  settings.value.web_search.provider === "minimax" ? "minimax_api_key" : "api_key",
);
const searchApiKey = computed({
  get: () => settings.value.web_search[apiKeyField.value],
  set: (key: string) => (settings.value.web_search[apiKeyField.value] = key),
});

const apiKeyPlaceholder = computed(() => {
  const provider = settings.value.web_search.provider;
  if (provider === "deepseek") return t("ui.toolCalls.dsApiKeyPlaceholder");
  if (provider === "kimi") return t("ui.toolCalls.kimiApiKeyPlaceholder");
  if (provider === "minimax") return t("ui.toolCalls.minimaxApiKeyPlaceholder");
  if (provider === "keenable") return t("ui.toolCalls.keenableApiKeyPlaceholder");
  return t("ui.toolCalls.apiKeyPlaceholder");
});

const providerHint = computed(() => {
  const provider = settings.value.web_search.provider;
  if (provider === "keenable") return t("ui.toolCalls.keenableHint");
  if (provider === "kimi") return t("ui.toolCalls.kimiHint");
  if (provider === "minimax") return t("ui.toolCalls.minimaxHint");
  if (provider === "deepseek") return t("ui.toolCalls.dsHint");
  return undefined;
});

// DeepSeek / Keenable 使用官方搜索端点，base_url 对它们是无效字段，切过去就清掉。
watch(
  () => settings.value.web_search.provider,
  (provider) => {
    if (provider === "deepseek" || provider === "keenable") settings.value.web_search.base_url = "";
  },
);

async function runTest() {
  if (testing.value) return;
  testing.value = true;
  try {
    // 测试前先落盘，确保后端用的是页面上最新配置
    await store.saveDraft("web_search");
    const result = await testWebSearch("LingChat");
    const parsed = JSON.parse(result) as { result_count?: number };
    showStatus(t("ui.toolCalls.testSuccess", { count: parsed.result_count ?? 0 }));
  } catch (error) {
    showStatus(t("ui.toolCalls.testFailed", { message: String(error) }), "var(--color-red-300)");
  } finally {
    testing.value = false;
  }
}
</script>
