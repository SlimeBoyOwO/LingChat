<template>
  <div class="space-y-4">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
      <p class="min-w-0 flex-1 text-sm leading-relaxed text-(--muted)">
        {{ t("ui.memory.hint.context") }}
      </p>
      <button type="button" class="stage-btn shrink-0" @click="load">
        <RefreshCw :size="15" />
        {{ t("ui.memory.refresh") }}
      </button>
    </div>

    <p v-if="loading" class="py-8 text-sm text-(--muted)">{{ t("ui.memory.loading") }}</p>

    <template v-else>
      <p v-if="error" class="text-xs break-words text-(--troubled)">{{ error }}</p>

      <p
        v-if="!request"
        class="rounded-lg border border-dashed border-(--rule) px-3 py-6 text-center text-sm text-(--muted)"
      >
        {{ t("ui.memory.context.empty") }}
      </p>

      <div v-else class="grid gap-4 lg:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)] lg:items-start">
        <div class="min-w-0 space-y-3">
          <section class="stage-card p-4">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <h4 class="text-sm font-semibold">{{ t("ui.memory.context.requestTitle") }}</h4>
              <span class="text-xs text-(--muted)">{{ request.at }}</span>
            </div>
            <dl class="mt-2 grid grid-cols-2 gap-x-4 gap-y-2 text-xs">
              <div v-for="item in requestItems" :key="item.key">
                <dt class="text-(--muted)">{{ item.label }}</dt>
                <dd class="mt-0.5 break-words tabular-nums">{{ item.value }}</dd>
              </div>
            </dl>
          </section>

          <section class="stage-card p-4">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <h4 class="text-sm font-semibold">{{ t("ui.memory.context.toolsTitle") }}</h4>
              <span
                class="text-xs"
                :class="request.toolSetChanged ? 'text-(--earned)' : 'text-(--muted)'"
              >
                {{
                  request.toolSetChanged
                    ? t("ui.memory.context.toolsChanged")
                    : t("ui.memory.context.toolsSame")
                }}
              </span>
            </div>
            <div v-if="request.toolSetChanged" class="mt-2 flex flex-wrap gap-1.5 text-xs">
              <span
                v-for="name in request.addedTools"
                :key="`add-${name}`"
                class="rounded-full border border-(--improved)/60 px-2 py-0.5 text-(--improved)"
              >
                + {{ name }}
              </span>
              <span
                v-for="name in request.removedTools"
                :key="`remove-${name}`"
                class="rounded-full border border-(--troubled)/60 px-2 py-0.5 text-(--troubled)"
              >
                − {{ name }}
              </span>
            </div>
            <p class="mt-2 text-xs text-(--muted)">{{ t("ui.memory.context.toolsHint") }}</p>
            <div class="mt-2 flex flex-wrap gap-1.5">
              <span
                v-for="name in request.tools"
                :key="name"
                class="rounded-full border border-(--rule) px-2 py-0.5 text-xs"
              >
                {{ name }}
              </span>
            </div>
          </section>
        </div>

        <div class="min-w-0 space-y-3">
          <section class="stage-card p-4">
            <h4 class="text-sm font-semibold">{{ t("ui.memory.context.usageTitle") }}</h4>
            <dl class="mt-2 grid grid-cols-2 gap-x-4 gap-y-2 text-xs">
              <div v-for="item in usageItems" :key="item.key">
                <dt class="text-(--muted)">{{ item.label }}</dt>
                <dd class="mt-0.5 tabular-nums">{{ item.value }}</dd>
              </div>
            </dl>
            <p class="mt-2 text-xs text-(--muted)">
              {{ usage ? t("ui.memory.context.usageHint") : t("ui.memory.context.usageMissing") }}
            </p>
          </section>

          <section class="stage-card p-4">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <h4 class="text-sm font-semibold">{{ t("ui.memory.context.ragTitle") }}</h4>
              <span
                class="text-xs"
                :class="toolRag.enabled ? 'text-(--improved)' : 'text-(--muted)'"
              >
                {{ toolRag.enabled ? t("ui.memory.context.ragOn") : t("ui.memory.context.ragOff") }}
              </span>
            </div>
            <p class="mt-1 text-xs text-(--muted)">
              {{
                t("ui.memory.context.ragMeta", {
                  name: toolRag.roleName ?? "—",
                  n: toolRag.capacity,
                })
              }}
            </p>
            <div v-if="toolRag.activated.length" class="mt-2 flex flex-wrap gap-1.5">
              <span
                v-for="name in toolRag.activated"
                :key="name"
                class="rounded-full border border-(--rule) px-2 py-0.5 text-xs"
              >
                {{ name }}
              </span>
            </div>
            <p v-else class="mt-2 text-xs text-(--muted)">
              {{ t("ui.memory.context.ragEmpty") }}
            </p>
          </section>
        </div>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RefreshCw } from "@lucide/vue";
import type { GameRole } from "@/stores/modules/game/state";
import { getLlmContextStatus, type LlmContextStatus } from "@/api/services/memory-debug";

const props = defineProps<{ role?: GameRole }>();
const { t } = useI18n();

const status = ref<LlmContextStatus | null>(null);
const loading = ref(false);
const error = ref("");

const request = computed(() => status.value?.request ?? null);
const usage = computed(() => status.value?.usage ?? null);
const toolRag = computed(
  () =>
    status.value?.toolRag ?? {
      enabled: false,
      capacity: 0,
      roleId: null,
      roleName: null,
      activated: [],
    },
);

const requestItems = computed(() => {
  const value = request.value;
  if (!value) return [];
  return [
    {
      key: "model",
      label: t("ui.memory.context.model"),
      value: `${value.provider} / ${value.model}`,
    },
    { key: "round", label: t("ui.memory.context.round"), value: value.round + 1 },
    { key: "messages", label: t("ui.memory.context.messages"), value: value.messageCount },
    { key: "system", label: t("ui.memory.context.systemChars"), value: value.systemChars },
    { key: "tools", label: t("ui.memory.context.toolCount"), value: value.tools.length },
  ];
});

const usageItems = computed(() => {
  const value = usage.value;
  if (!value) return [];
  const rate =
    value.promptTokens > 0
      ? `${((value.cachedTokens / value.promptTokens) * 100).toFixed(1)}%`
      : "—";
  return [
    { key: "prompt", label: t("ui.memory.context.promptTokens"), value: value.promptTokens },
    {
      key: "completion",
      label: t("ui.memory.context.completionTokens"),
      value: value.completionTokens,
    },
    { key: "cached", label: t("ui.memory.context.cachedTokens"), value: value.cachedTokens },
    { key: "rate", label: t("ui.memory.context.cacheRate"), value: rate },
  ];
});

async function load() {
  if (loading.value) return;
  loading.value = true;
  error.value = "";
  try {
    status.value = await getLlmContextStatus(props.role?.roleId);
  } catch (err) {
    status.value = null;
    error.value = String(err);
  } finally {
    loading.value = false;
  }
}

watch(() => props.role?.roleId, load, { immediate: true });
</script>
