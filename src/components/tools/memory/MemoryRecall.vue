<template>
  <div class="space-y-4">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
      <p class="min-w-0 flex-1 text-sm leading-relaxed text-(--muted)">
        {{ t("ui.memory.hint.recall") }}
      </p>
      <span
        v-if="status"
        class="shrink-0 rounded-full border px-2.5 py-1 text-xs"
        :class="
          status === 'ready'
            ? 'border-(--improved)/60 text-(--improved)'
            : 'border-(--rule) text-(--muted)'
        "
      >
        {{ t(`ui.memory.recall.status.${status}`) }}
      </span>
      <button type="button" class="stage-btn shrink-0" @click="load">
        <RefreshCw :size="15" />
        {{ t("ui.memory.refresh") }}
      </button>
    </div>

    <p v-if="loading" class="py-8 text-sm text-(--muted)">{{ t("ui.memory.loading") }}</p>

    <template v-else>
      <p
        v-if="mismatch"
        class="rounded-lg border border-(--earned)/50 px-3 py-2 text-xs text-(--earned)"
      >
        {{ t("ui.memory.recall.roleMismatch", { id: snapshot?.roleId }) }}
      </p>

      <div class="grid gap-4 lg:grid-cols-[minmax(0,1.7fr)_minmax(0,1fr)] lg:items-start">
        <div class="min-w-0 space-y-3">
          <section v-if="snapshot" class="stage-card px-4 py-3">
            <p class="text-sm break-words">
              {{ t("ui.memory.recall.query", { query: snapshot.query || "—" }) }}
            </p>
            <div class="mt-2 text-xs text-(--muted)">
              {{ t("ui.memory.recall.hitCount", { n: hits.length }) }}
            </div>
          </section>

          <p
            v-if="status === 'disabled'"
            class="rounded-lg border border-(--rule) px-3 py-2 text-xs text-(--muted)"
          >
            {{ t("ui.memory.recall.hintOff") }}
          </p>

          <p v-if="error" class="text-xs break-words text-(--troubled)">{{ error }}</p>

          <p
            v-if="!snapshot && !loading"
            class="rounded-lg border border-dashed border-(--rule) px-3 py-6 text-center text-sm text-(--muted)"
          >
            {{ t("ui.memory.recall.empty") }}
          </p>

          <p
            v-if="snapshot && !hits.length"
            class="rounded-lg border border-dashed border-(--rule) px-3 py-5 text-center text-sm text-(--muted)"
          >
            {{ t("ui.memory.recall.noHits") }}
          </p>

          <ul v-if="hits.length" class="stage-list">
            <li v-for="(hit, index) in hits" :key="hit.uid" class="px-4 py-3">
              <div class="mb-1 flex flex-wrap items-center gap-2 text-xs text-(--muted)">
                <span class="tabular-nums">#{{ index + 1 }}</span>
                <span v-if="hit.eventTime">{{ hit.eventTime }}</span>
                <span class="ms-auto tabular-nums">
                  {{ t("ui.memory.recall.score", { score: hit.score.toFixed(3) }) }}
                </span>
              </div>
              <p class="text-sm leading-relaxed break-words">{{ hit.fact }}</p>
              <p v-if="hit.noteTitle" class="mt-1 text-xs break-words text-(--muted)">
                {{ t("ui.memory.recall.fromNote", { title: hit.noteTitle }) }}
              </p>
            </li>
          </ul>
        </div>

        <div class="min-w-0 space-y-3">
          <section v-if="snapshot" class="stage-card p-4">
            <h4 class="text-sm font-semibold">{{ t("ui.memory.recall.diagnostics") }}</h4>
            <dl class="mt-2 grid grid-cols-2 gap-x-4 gap-y-2 text-xs">
              <div v-for="item in diagnostics" :key="item.key">
                <dt class="text-(--muted)">{{ item.label }}</dt>
                <dd class="mt-0.5 tabular-nums">{{ item.value }}</dd>
              </div>
            </dl>
          </section>

          <section v-if="stats" class="stage-card p-4">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <h4 class="text-sm font-semibold">{{ t("ui.memory.recall.cache.title") }}</h4>
              <span class="text-xs text-(--muted)">
                {{ t("ui.memory.recall.cache.searches", { n: stats.searches }) }}
              </span>
            </div>
            <div class="mt-3 grid gap-4 sm:grid-cols-2 lg:grid-cols-1">
              <div v-for="group in cacheGroups" :key="group.key">
                <h5 class="text-xs font-semibold text-(--accent-color)">{{ group.label }}</h5>
                <dl class="mt-1 grid grid-cols-2 gap-x-3 gap-y-1 text-xs">
                  <div
                    v-for="item in group.items"
                    :key="item.key"
                    class="flex justify-between gap-2"
                  >
                    <dt class="text-(--muted)">{{ item.label }}</dt>
                    <dd class="tabular-nums">{{ item.value }}</dd>
                  </div>
                </dl>
              </div>
            </div>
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
import {
  getMemoryCacheStats,
  getMemoryRecallSnapshot,
  type LruStats,
  type MemoryCacheStats,
  type MemoryRecallSnapshot,
} from "@/api/services/memory-debug";

const props = defineProps<{ role?: GameRole }>();
const { t } = useI18n();

const snapshot = ref<MemoryRecallSnapshot | null>(null);
const stats = ref<MemoryCacheStats | null>(null);
const loading = ref(false);
const error = ref("");

const status = computed(() => snapshot.value?.status ?? "");
const hits = computed(() => snapshot.value?.hits ?? []);
const mismatch = computed(
  () => !!snapshot.value && !!props.role && snapshot.value.roleId !== props.role.roleId,
);

const diagnostics = computed(() => {
  const value = snapshot.value;
  if (!value) return [];
  const yesNo = (flag: boolean) =>
    t(flag ? "ui.memory.recall.diag.yes" : "ui.memory.recall.diag.no");
  return [
    {
      key: "candidates",
      label: t("ui.memory.recall.diag.candidates"),
      value: value.candidateCount,
    },
    { key: "embedded", label: t("ui.memory.recall.diag.embedded"), value: value.embeddedCount },
    { key: "topK", label: t("ui.memory.recall.diag.topK"), value: value.topK },
    { key: "threshold", label: t("ui.memory.recall.diag.threshold"), value: value.threshold },
    { key: "elapsed", label: t("ui.memory.recall.diag.elapsed"), value: `${value.elapsedMs} ms` },
    {
      key: "vectorHit",
      label: t("ui.memory.recall.diag.vectorHit"),
      value: yesNo(value.cache.query_vector_hit),
    },
    {
      key: "resultHit",
      label: t("ui.memory.recall.diag.resultHit"),
      value: yesNo(value.cache.result_hit),
    },
    { key: "model", label: t("ui.memory.recall.diag.model"), value: value.model ?? "—" },
  ];
});

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

function lruItems(value: LruStats) {
  return [
    { key: "hits", label: t("ui.memory.recall.cache.hits"), value: value.hits },
    { key: "misses", label: t("ui.memory.recall.cache.misses"), value: value.misses },
    { key: "entries", label: t("ui.memory.recall.cache.entries"), value: value.entries },
    { key: "evictions", label: t("ui.memory.recall.cache.evictions"), value: value.evictions },
    {
      key: "retained",
      label: t("ui.memory.recall.cache.retained"),
      value: formatBytes(value.retained_bytes),
    },
  ];
}

const cacheGroups = computed(() =>
  stats.value
    ? [
        {
          key: "query_vectors",
          label: t("ui.memory.recall.cache.queryVectors"),
          items: lruItems(stats.value.query_vectors),
        },
        {
          key: "results",
          label: t("ui.memory.recall.cache.results"),
          items: lruItems(stats.value.results),
        },
      ]
    : [],
);

async function load() {
  if (loading.value) return;
  loading.value = true;
  error.value = "";
  const [recall, cache] = await Promise.allSettled([
    getMemoryRecallSnapshot(),
    getMemoryCacheStats(),
  ]);
  if (recall.status === "fulfilled") snapshot.value = recall.value;
  else {
    snapshot.value = null;
    error.value = String(recall.reason);
  }
  if (cache.status === "fulfilled") stats.value = cache.value;
  else if (recall.status === "fulfilled") error.value = String(cache.reason);
  loading.value = false;
}

watch(() => props.role?.roleId, load, { immediate: true });
</script>
