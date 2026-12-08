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
        <li
          v-for="(item, index) in filtered"
          :key="item.key"
          :class="{ 'sm:col-span-2 lg:col-span-3': expanded === item.key }"
        >
          <article
            class="note-slip relative rounded-[3px] border border-(--rule) bg-(--note) px-4 pt-5 pb-3 text-(--ink) transition-transform duration-200 hover:rotate-0"
            :class="expanded === item.key ? '' : tilt(index)"
          >
            <span
              aria-hidden="true"
              class="absolute -top-2 left-1/2 h-4 w-16 -translate-x-1/2 -rotate-2 rounded-[1px] bg-(--accent-color)/25"
            ></span>

            <button
              type="button"
              class="flex w-full items-start gap-2 text-start"
              :aria-expanded="expanded === item.key"
              @click="toggle(item.key)"
            >
              <span class="min-w-0 flex-1">
                <span class="font-journal block text-base break-words">
                  {{ item.note.title || t("ui.memory.notes.untitled") }}
                </span>
                <span
                  v-if="expanded !== item.key"
                  class="mt-1 line-clamp-3 text-sm break-words text-(--muted)"
                >
                  {{ item.note.summary || item.note.content }}
                </span>
              </span>
              <ChevronDown
                :size="16"
                class="mt-1 shrink-0 text-(--muted) transition-transform"
                :class="{ 'rotate-180': expanded === item.key }"
              />
            </button>

            <div
              v-if="expanded === item.key"
              class="mt-3 grid grid-cols-1 gap-4 md:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]"
            >
              <p
                v-if="item.note.source === 'compression'"
                class="journal-rules font-journal rounded-[3px] px-1 text-sm leading-7 break-words whitespace-pre-wrap"
              >
                {{ item.note.summary }}
              </p>
              <MarkdownText
                v-else
                :content="item.note.content ?? ''"
                class="journal-rules font-journal rounded-[3px] px-1 leading-7 break-words"
              />
              <div class="min-w-0">
                <p class="stage-caption">{{ t("ui.memory.notes.unitsTitle") }}</p>
                <ol class="space-y-2">
                  <li
                    v-for="(unit, unitIndex) in item.note.units"
                    :key="unitIndex"
                    class="rounded-[3px] border border-(--rule) px-3 py-2 text-sm"
                  >
                    <p class="break-words">{{ unit.fact }}</p>
                    <div
                      class="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-(--muted)"
                    >
                      <span v-if="unit.eventTime">{{ unit.eventTime }}</span>
                      <span v-if="item.note.source === 'compression'">
                        {{
                          unit.lineStartId !== null
                            ? t("ui.memory.notes.lineRange", {
                                start: unit.lineStartId,
                                end: unit.lineEndId ?? unit.lineStartId,
                              })
                            : t("ui.memory.notes.unsaved")
                        }}
                      </span>
                    </div>
                    <details v-if="unit.sourceText" class="mt-1 text-xs text-(--muted)">
                      <summary class="cursor-pointer select-none">
                        {{ t("ui.memory.notes.sourceText") }}
                      </summary>
                      <p class="mt-1 break-words whitespace-pre-wrap">{{ unit.sourceText }}</p>
                    </details>
                  </li>
                </ol>
              </div>
            </div>

            <div
              class="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-(--muted)"
            >
              <span
                class="rounded-full border px-1.5 py-px"
                :class="
                  item.note.scope === 'save'
                    ? 'border-(--binding)/50 text-(--binding)'
                    : 'border-(--accent-color)/50 text-(--accent-color)'
                "
              >
                {{ t(`ui.memory.notes.source.${item.note.scope}`) }}
              </span>
              <span>{{ t(`ui.memory.notes.kind.${item.note.source}`) }}</span>
              <span v-if="item.note.units.length">
                {{ t("ui.memory.notes.unitCount", { n: item.note.units.length }) }}
              </span>
              <time class="ms-auto whitespace-nowrap">{{ noteTime(item.note) }}</time>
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
import { ChevronDown, NotebookPen, RefreshCw, Search } from "@lucide/vue";
import type { GameRole } from "@/stores/modules/game/state";
import {
  getRoleMemoryNotes,
  type MemoryNoteView,
  type RoleMemoryNotes,
} from "@/api/services/memory-debug";

const props = defineProps<{ role?: GameRole }>();
const { t } = useI18n();

// 小纸条的轻微倾斜，悬停时回正
const TILTS = ["-rotate-1", "rotate-[0.7deg]", "-rotate-[0.5deg]", "rotate-1"] as const;
const tilt = (index: number) => TILTS[index % TILTS.length];

type SourceFilter = "all" | MemoryNoteView["scope"];

const data = ref<RoleMemoryNotes | null>(null);
const loading = ref(false);
const error = ref("");
const scope = ref<SourceFilter>("all");
const query = ref("");
const expanded = ref<string | null>(null);

const scopes = computed(() => [
  { key: "all" as const, label: t("ui.memory.notes.scope.all") },
  { key: "save" as const, label: t("ui.memory.notes.scope.save") },
  { key: "global" as const, label: t("ui.memory.notes.scope.global") },
]);

const items = computed(() =>
  (data.value?.notes ?? [])
    .map((note, index) => ({ note, key: `${note.scope}:${note.source}:${index}` }))
    .sort((left, right) => right.note.createdAt.localeCompare(left.note.createdAt)),
);

const filtered = computed(() => {
  const keyword = query.value.trim().toLowerCase();
  const matches = (text: string | null) => !!text && text.toLowerCase().includes(keyword);
  return items.value.filter(
    ({ note }) =>
      (scope.value === "all" || note.scope === scope.value) &&
      (!keyword ||
        matches(note.title) ||
        matches(note.summary) ||
        matches(note.content) ||
        note.units.some((unit) => matches(unit.fact))),
  );
});

function toggle(key: string) {
  expanded.value = expanded.value === key ? null : key;
}

function formatTime(value: string) {
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? value
    : new Intl.DateTimeFormat(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
      }).format(date);
}

function noteTime(note: MemoryNoteView) {
  if (note.timeStart && note.timeEnd && note.timeStart !== note.timeEnd) {
    return `${note.timeStart} ~ ${note.timeEnd}`;
  }
  return note.timeStart ?? note.timeEnd ?? formatTime(note.createdAt);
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
