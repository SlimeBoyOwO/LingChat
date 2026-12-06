<template>
  <div class="space-y-6">
    <p v-if="plugin.description" class="text-sm leading-relaxed text-(--muted)">
      {{ plugin.description }}
    </p>

    <p v-if="plugin.error" class="text-sm text-red-300">{{ plugin.error }}</p>
    <!-- 启动阶段未能运行的原因（前置未就绪 / 启动入口失败，插件已被自动禁用） -->
    <p v-if="plugin.startup_error" class="text-sm whitespace-pre-line text-amber-300">
      {{ formatPluginError(plugin.startup_error) }}
    </p>

    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="stage-segment" role="tablist">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          type="button"
          role="tab"
          :aria-pressed="activeTab === tab.id"
          :aria-selected="activeTab === tab.id"
          @click="activeTab = tab.id"
        >
          {{ tab.label }}
        </button>
      </div>
      <button
        v-if="activeTab === 'config' && plugin.config_schema.length"
        type="button"
        class="stage-btn-primary"
        :disabled="saving || !dirty"
        @click="save"
      >
        <LoaderCircle v-if="saving" :size="15" class="animate-spin" />
        <Save v-else :size="15" />
        {{ t("settings.plugins.saveConfig") }}
      </button>
    </div>

    <p
      v-if="error"
      class="rounded-xl border border-red-400/30 bg-red-500/10 px-4 py-2.5 text-sm whitespace-pre-line text-red-200"
    >
      {{ error }}
    </p>

    <!-- 配置 -->
    <template v-if="activeTab === 'config'">
      <p
        v-if="!plugin.config_schema.length"
        class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
      >
        {{ t("settings.plugins.noConfig") }}
      </p>
      <template v-else>
        <div class="stage-list">
          <div
            v-for="field in plugin.config_schema"
            :key="field.key"
            class="flex gap-x-6 gap-y-3 px-4 py-3.5 md:px-5"
            :class="field.kind === 'boolean' ? 'flex-wrap items-center' : 'flex-col'"
          >
            <div class="min-w-0" :class="{ 'flex-1 basis-60': field.kind === 'boolean' }">
              <label :for="`plugin-config-${field.key}`" class="text-sm font-medium">
                {{ field.label }}
              </label>
              <!-- 字段说明：告诉用户这里该填什么、去哪儿拿 -->
              <p
                v-if="field.hint"
                class="mt-1 text-xs leading-relaxed whitespace-pre-line text-(--muted)"
              >
                {{ field.hint }}
              </p>
            </div>
            <Toggle
              v-if="field.kind === 'boolean'"
              :checked="draft[field.key] === true"
              @change="(v: boolean) => (draft[field.key] = v)"
            />
            <input
              v-else
              :id="`plugin-config-${field.key}`"
              class="stage-field"
              :type="
                field.kind === 'secret' ? 'password' : field.kind === 'number' ? 'number' : 'text'
              "
              :value="draft[field.key] ?? ''"
              :placeholder="field.kind === 'secret' ? t('settings.plugins.secretKeepHint') : ''"
              @input="draft[field.key] = ($event.target as HTMLInputElement).value"
            />
          </div>
        </div>
        <p class="px-1 text-xs leading-relaxed text-(--muted)">
          {{ t("settings.plugins.configApplyHint") }}
        </p>
      </template>
    </template>

    <!-- 携带资源 -->
    <template v-else-if="activeTab === 'resources'">
      <p
        v-if="!resources.length"
        class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
      >
        {{ resourcesLoading ? t("settings.shared.loading") : t("settings.plugins.resourcesEmpty") }}
      </p>
      <section v-else>
        <h3 class="stage-caption">
          {{ t("settings.plugins.resourcesTitle") }}（{{
            plugin.resources.map((k) => kindLabel(k as ResourceKind)).join(" / ")
          }}）
        </h3>
        <div class="stage-list">
          <div
            v-for="res in resources"
            :key="res.kind + '/' + res.key"
            class="flex items-center gap-2.5 px-4 py-2.5 text-sm md:px-5"
          >
            <span
              class="shrink-0 rounded-md border border-(--rule) px-1.5 py-0.5 text-[11px] text-(--muted)"
            >
              {{ kindLabel(res.kind) }}
            </span>
            <span class="min-w-0 flex-1 truncate">{{ res.name }}</span>
            <span
              v-if="res.conflict"
              class="shrink-0 text-xs text-amber-300"
              :title="t('settings.plugins.resourceConflictHint')"
            >
              {{ t("settings.plugins.resourceConflict") }}
            </span>
            <span v-else-if="res.hidden" class="shrink-0 text-xs text-(--muted)">
              {{ t("settings.plugins.resourceHidden") }}
            </span>

            <button
              v-if="res.hidden"
              type="button"
              class="stage-btn px-2.5 py-1 text-xs"
              @click="restoreResource(res)"
            >
              {{ t("settings.plugins.resourceRestore") }}
            </button>
            <template v-else>
              <button
                v-if="!res.conflict"
                type="button"
                class="stage-btn-primary px-2.5 py-1 text-xs"
                :title="t('settings.plugins.resourceKeepHint')"
                @click="keepResource(res)"
              >
                {{ t("settings.plugins.resourceKeep") }}
              </button>
              <button
                type="button"
                class="stage-btn px-2.5 py-1 text-xs"
                @click="hideResource(res)"
              >
                {{ t("settings.plugins.resourceHide") }}
              </button>
            </template>
          </div>
        </div>
      </section>
    </template>

    <!-- 详情 -->
    <template v-else>
      <section v-if="plugin.tools.length">
        <h3 class="stage-caption">{{ t("settings.plugins.details.tools") }}</h3>
        <div class="flex flex-wrap gap-1.5">
          <span
            v-for="tool in plugin.tools"
            :key="tool"
            class="rounded-md border border-(--rule) bg-white/5 px-2 py-0.5 font-mono text-xs"
          >
            {{ tool }}
          </span>
        </div>
      </section>

      <section v-if="plugin.env.length">
        <h3 class="stage-caption">{{ t("settings.plugins.envHint") }}</h3>
        <div v-for="env in plugin.env" :key="env.key" class="flex items-center gap-2 py-0.5">
          <span class="font-mono text-xs">{{ env.key }}</span>
          <span class="rounded-md border border-(--rule) px-1.5 py-0.5 text-[11px] text-(--muted)">
            {{ t("settings.plugins.envFromProcess") }}
          </span>
        </div>
      </section>

      <section v-if="plugin.depends_on.length">
        <h3 class="stage-caption">{{ t("settings.plugins.dependsOn") }}</h3>
        <div class="flex flex-wrap gap-1.5">
          <span
            v-for="dep in plugin.depends_on"
            :key="dep"
            class="rounded-md border border-(--rule) bg-white/5 px-2 py-0.5 font-mono text-xs"
          >
            {{ dep }}
          </span>
        </div>
      </section>

      <section v-if="plugin.ws.length">
        <h3 class="stage-caption">{{ t("settings.plugins.wsTitle") }}</h3>
        <div
          v-for="conn in plugin.ws"
          :key="conn.id"
          class="flex items-center gap-2 py-0.5 text-xs"
        >
          <span class="size-1.5 shrink-0 rounded-full" :class="wsStateDot(conn.state)" />
          <span class="font-mono">{{ conn.id }}</span>
          <span class="text-(--muted)">{{ wsModeLabel(conn.mode) }}</span>
          <span class="text-(--muted)">{{ wsStateLabel(conn.state) }}</span>
        </div>
      </section>

      <p
        v-if="
          !plugin.tools.length &&
          !plugin.env.length &&
          !plugin.depends_on.length &&
          !plugin.ws.length
        "
        class="rounded-xl border border-dashed border-(--rule) px-6 py-10 text-center text-sm text-(--muted)"
      >
        {{ t("settings.plugins.details.empty") }}
      </p>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { LoaderCircle, Save } from "@lucide/vue";
import { Toggle } from "@/components/base";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { useUIStore } from "@/stores/modules/ui/ui";
import {
  pluginResourceHide,
  pluginResourceKeep,
  pluginResourceRestore,
  pluginResources,
  savePluginConfig,
  type PluginInfo,
  type PluginResourceEntry,
  type ResourceKind,
} from "@/api/services/plugins";
import { formatPluginError, kindLabel, wsModeLabel, wsStateDot, wsStateLabel } from "./display";

/** 插件页右侧的单个插件详情；父级按插件 id 作 key，换插件即重建。 */
const props = defineProps<{ plugin: PluginInfo }>();

const emit = defineEmits<{ (e: "saved"): void }>();

const { t } = useI18n();
const dialogStore = useDialogStore();
const uiStore = useUIStore();

type PluginTab = "config" | "resources" | "details";

/** 表单值：布尔保留为布尔，其余统一用字符串（后端保存时会按声明类型归一化）。 */
type FieldValue = string | boolean;

const activeTab = ref<PluginTab>("config");
const draft = ref<Record<string, FieldValue>>({});
const baseline = ref("");
const saving = ref(false);
const error = ref("");
const resources = ref<PluginResourceEntry[]>([]);
const resourcesLoading = ref(false);
let resourcesLoaded = false;

const tabs = computed(() => {
  const list: { id: PluginTab; label: string }[] = [
    { id: "config", label: t("settings.plugins.tabs.config") },
  ];
  if (props.plugin.resources.length) {
    list.push({ id: "resources", label: t("settings.plugins.tabs.resources") });
  }
  list.push({ id: "details", label: t("settings.plugins.tabs.details") });
  return list;
});

/** 规范化快照：secret 只在用户填了值时才计入，用来判断是否有未保存改动。 */
const snapshotOf = (plugin: PluginInfo, values: Record<string, FieldValue>): string =>
  JSON.stringify(
    plugin.config_schema.map((field) => [
      field.key,
      field.kind === "secret" ? (values[field.key] as string) || null : (values[field.key] ?? ""),
    ]),
  );

const dirty = computed(() => snapshotOf(props.plugin, draft.value) !== baseline.value);

const initDraft = () => {
  const plugin = props.plugin;
  const next: Record<string, FieldValue> = {};
  for (const field of plugin.config_schema) {
    // secret 不回填：留空保存时后端会保留旧值
    if (field.kind === "secret") {
      next[field.key] = "";
      continue;
    }
    const saved = plugin.config?.[field.key];
    const fallback = saved !== undefined && saved !== null ? saved : field.default;
    if (fallback !== undefined && fallback !== null) {
      next[field.key] = typeof fallback === "boolean" ? fallback : String(fallback);
    } else {
      next[field.key] = field.kind === "boolean" ? false : "";
    }
  }
  draft.value = next;
  baseline.value = snapshotOf(plugin, next);
};
initDraft();

const loadResources = async () => {
  if (!props.plugin.resources.length) return;
  resourcesLoading.value = true;
  try {
    resources.value = await pluginResources(props.plugin.id);
    resourcesLoaded = true;
  } catch (e) {
    error.value = String(e);
  } finally {
    resourcesLoading.value = false;
  }
};

const refreshResources = async () => {
  resourcesLoaded = false;
  await loadResources();
};

const resourceKey = (res: PluginResourceEntry) => `${res.kind}/${res.key}`;

const hideResource = async (res: PluginResourceEntry) => {
  try {
    await pluginResourceHide(props.plugin.id, resourceKey(res));
    await refreshResources();
  } catch (e) {
    error.value = String(e);
  }
};

const restoreResource = async (res: PluginResourceEntry) => {
  try {
    await pluginResourceRestore(props.plugin.id, resourceKey(res));
    await refreshResources();
  } catch (e) {
    error.value = String(e);
  }
};

const keepResource = async (res: PluginResourceEntry) => {
  const confirmed = await dialogStore.confirm(
    t("settings.plugins.resourceKeepConfirm", {
      name: res.name,
      kind: kindLabel(res.kind),
    }),
  );
  if (!confirmed) return;
  try {
    await pluginResourceKeep(props.plugin.id, resourceKey(res));
    await refreshResources();
  } catch (e) {
    error.value = String(e);
  }
};

watch(activeTab, (tab) => {
  if (tab === "resources" && !resourcesLoaded) void loadResources();
});

/** 有未保存的配置改动时询问是否放弃；返回 true 表示可以离开 */
const confirmDiscard = async (): Promise<boolean> => {
  if (saving.value) return false;
  if (!dirty.value) return true;
  return dialogStore.confirm(
    t("settings.plugins.discardMessage"),
    t("settings.plugins.discardTitle"),
  );
};

const buildPayload = (): Record<string, unknown> => {
  const payload: Record<string, unknown> = {};
  for (const field of props.plugin.config_schema) {
    const value = draft.value[field.key];
    // secret 留空 = 保持原值，不放进 payload
    if (field.kind === "secret" && !value) continue;
    payload[field.key] = value;
  }
  return payload;
};

const save = async () => {
  if (saving.value) return;
  saving.value = true;
  error.value = "";
  try {
    await savePluginConfig(props.plugin.id, buildPayload());
    // 已保存的 secret 不回显，清空输入后以当前草稿作为新基线
    for (const field of props.plugin.config_schema) {
      if (field.kind === "secret") draft.value[field.key] = "";
    }
    baseline.value = snapshotOf(props.plugin, draft.value);
    uiStore.showSuccess({ title: t("settings.plugins.saved"), duration: 2000 });
    emit("saved");
  } catch (e) {
    error.value = t("settings.plugins.saveFailed", { error: String(e) });
  } finally {
    saving.value = false;
  }
};

defineExpose({ confirmDiscard });
</script>
