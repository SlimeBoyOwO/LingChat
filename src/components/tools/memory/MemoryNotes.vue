<template>
  <div class="space-y-4">
    <div class="flex flex-wrap items-center gap-2">
      <div class="stage-segment">
        <button
          v-for="item in scopes"
          :key="item.key"
          type="button"
          :aria-pressed="scope === item.key"
          @click="scope = item.key"
        >
          {{ item.label }}
        </button>
      </div>
      <label class="relative min-w-48 flex-1">
        <Search
          :size="15"
          class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-(--muted)"
        />
        <input
          v-model="query"
          type="search"
          class="glass-input ps-8"
          :placeholder="t('ui.memory.notes.searchPlaceholder')"
        />
      </label>
      <button type="button" class="stage-btn" @click="load">
        <RefreshCw :size="15" />
        {{ t("ui.memory.refresh") }}
      </button>
    </div>

    <p v-if="loading" class="py-8 text-sm text-(--muted)">{{ t("ui.memory.loading") }}</p>

    <section v-else-if="error" class="stage-card p-5 text-sm">
      <p class="text-(--troubled)">{{ t("ui.memory.loadFailed") }}</p>
      <p class="mt-2 text-xs break-words text-(--muted)">{{ error }}</p>
    </section>

    <template v-else-if="data">
      <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-(--muted)">
        <span>{{ t("ui.memory.notes.total", { n: filtered.length }) }}</span>
        <span>
          {{
            data.activeSaveId
              ? t("ui.memory.notes.saveBound", { id: data.activeSaveId })
              : t("ui.memory.notes.freeChat")
          }}
        </span>
      </div>

      <div
        v-if="!filtered.length"
        class="flex h-full min-h-24 flex-col items-center justify-center gap-3 text-center text-sm text-(--muted)"
      >
        <NotebookPen :size="30" :stroke-width="1.4" aria-hidden="true" />
        <p>{{ query.trim() ? t("ui.memory.notes.emptySearch") : t("ui.memory.notes.empty") }}</p>
      </div>

      <ul
        v-else
        class="grid grid-cols-1 items-start gap-x-4 gap-y-6 pt-1 sm:grid-cols-2 lg:grid-cols-3"
      >
        <li v-for="(item, index) in filtered" :key="item.source + ':' + item.note.id">
          <article
            class="note-slip relative rounded-[3px] border border-(--rule) bg-(--note) px-4 pt-5 pb-3 text-(--ink) transition-transform duration-200 hover:rotate-0"
            :class="tilt(index)"
          >
            <span
              aria-hidden="true"
              class="absolute -top-2 left-1/2 h-4 w-16 -translate-x-1/2 -rotate-2 rounded-[1px] bg-(--accent-color)/25"
            ></span>
            <MarkdownText :content="item.note.content" class="font-journal break-words" />
            <div
              class="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-(--muted)"
            >
              <span
                class="rounded-full border px-1.5 py-px"
                :class="
                  item.source === 'save'
                    ? 'border-(--binding)/50 text-(--binding)'
                    : 'border-(--accent-color)/50 text-(--accent-color)'
                "
              >
                {{ t(`ui.memory.notes.source.${item.source}`) }}
              </span>
              <span
                v-for="tag in item.note.tags"
                :key="tag"
                class="inline-flex min-w-0 items-center gap-0.5"
              >
                <Tag :size="10" class="shrink-0" />
                <span class="truncate">{{ tag }}</span>
              </span>
              <time class="ms-auto whitespace-nowrap">{{ formatTime(item.note.created_at) }}</time>
            </div>
          </article>
        </li>
      </ul>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { MarkdownText } from "@/components/base";
import { NotebookPen, RefreshCw, Search, Tag } from "@lucide/vue";
import type { GameRole } from "@/stores/modules/game/state";
import { getRoleMemoryNotes, type RoleMemoryNotes } from "@/api/services/memory-debug";

const props = defineProps<{ role?: GameRole }>();
const { t } = useI18n();

// 小纸条的轻微倾斜，悬停时回正
const TILTS = ["-rotate-1", "rotate-[0.7deg]", "-rotate-[0.5deg]", "rotate-1"] as const;
const tilt = (index: number) => TILTS[index % TILTS.length];

type NoteScope = "save" | "role";
type SourceFilter = "all" | NoteScope;

const data = ref<RoleMemoryNotes | null>(null);
const loading = ref(false);
const error = ref("");
const scope = ref<SourceFilter>("all");
const query = ref("");

const scopes = computed(() => [
  { key: "all" as const, label: t("ui.memory.notes.scope.all") },
  { key: "save" as const, label: t("ui.memory.notes.scope.save") },
  { key: "role" as const, label: t("ui.memory.notes.scope.role") },
]);

const items = computed(() => {
  const list = [
    ...(data.value?.saveNotes ?? []).map((note) => ({ note, source: "save" as const })),
    ...(data.value?.roleNotes ?? []).map((note) => ({ note, source: "role" as const })),
  ];
  return list.sort((left, right) => right.note.created_at.localeCompare(left.note.created_at));
});

const filtered = computed(() => {
  const keyword = query.value.trim().toLowerCase();
  return items.value.filter(
    (item) =>
      (scope.value === "all" || item.source === scope.value) &&
      (!keyword ||
        item.note.content.toLowerCase().includes(keyword) ||
        item.note.tags.some((tag) => tag.toLowerCase().includes(keyword))),
  );
});

function formatTime(value: string) {
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? value
    : new Intl.DateTimeFormat(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
      }).format(date);
}

async function load() {
  const roleId = props.role?.roleId;
  if (!roleId || loading.value) return;
  loading.value = true;
  error.value = "";
  try {
    data.value = await getRoleMemoryNotes(roleId);
  } catch (caught) {
    data.value = null;
    error.value = String(caught);
  } finally {
    loading.value = false;
  }
}

watch(() => props.role?.roleId, load, { immediate: true });
</script>

<style scoped>
.note-slip {
  box-shadow:
    0 1px var(--edge),
    0 6px 16px #10182342;
}
</style>
