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
      <button type="button" class="stage-btn" :disabled="busy" @click="startCreate">
        <Plus :size="15" />
        {{ t("ui.memory.notes.create") }}
      </button>
      <button type="button" class="stage-btn" :disabled="busy" @click="load">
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
      <p v-if="actionError" class="text-xs break-words text-(--troubled)">{{ actionError }}</p>

      <section v-if="draft" class="stage-card space-y-2 p-4">
        <p class="text-sm font-semibold">{{ t("ui.memory.notes.create") }}</p>
        <input
          v-model="draft.title"
          type="text"
          class="glass-input w-full"
          :placeholder="t('ui.memory.notes.titleLabel')"
        />
        <textarea
          v-model="draft.content"
          rows="5"
          class="glass-input w-full resize-y"
          :placeholder="t('ui.memory.notes.contentLabel')"
        ></textarea>
        <div class="flex justify-end gap-2">
          <button type="button" class="stage-btn" :disabled="busy" @click="draft = null">
            {{ t("ui.memory.notes.cancel") }}
          </button>
          <button type="button" class="stage-btn" :disabled="busy" @click="saveDraft">
            {{ t("ui.memory.notes.save") }}
          </button>
        </div>
      </section>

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
              <div v-if="noteEditor?.key === item.key" class="space-y-2">
                <input
                  v-model="noteEditor.title"
                  type="text"
                  class="glass-input w-full"
                  :placeholder="t('ui.memory.notes.titleLabel')"
                />
                <textarea
                  v-model="noteEditor.body"
                  rows="6"
                  class="glass-input w-full resize-y"
                  :placeholder="
                    item.note.scope === 'global'
                      ? t('ui.memory.notes.contentLabel')
                      : t('ui.memory.notes.summaryLabel')
                  "
                ></textarea>
                <div class="flex justify-end gap-2">
                  <button
                    type="button"
                    class="stage-btn"
                    :disabled="busy"
                    @click="noteEditor = null"
                  >
                    {{ t("ui.memory.notes.cancel") }}
                  </button>
                  <button type="button" class="stage-btn" :disabled="busy" @click="saveNote(item)">
                    {{ t("ui.memory.notes.save") }}
                  </button>
                </div>
              </div>
              <template v-else>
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
              </template>

              <div class="min-w-0">
                <p class="stage-caption">{{ t("ui.memory.notes.unitsTitle") }}</p>
                <ol class="space-y-2">
                  <li
                    v-for="unit in item.note.units"
                    :key="unitKey(unit)"
                    class="rounded-[3px] border border-(--rule) px-3 py-2 text-sm"
                  >
                    <template
                      v-if="
                        unitEditor?.noteKey === item.key && unitEditor?.unitKey === unitKey(unit)
                      "
                    >
                      <div class="space-y-2">
                        <textarea
                          v-model="unitEditor.fact"
                          rows="2"
                          class="glass-input w-full resize-y"
                          :placeholder="t('ui.memory.notes.factLabel')"
                        ></textarea>
                        <input
                          v-model="unitEditor.eventTime"
                          type="text"
                          class="glass-input w-full"
                          :placeholder="t('ui.memory.notes.eventTimeLabel')"
                        />
                        <div class="flex justify-end gap-2">
                          <button
                            type="button"
                            class="stage-btn"
                            :disabled="busy"
                            @click="unitEditor = null"
                          >
                            {{ t("ui.memory.notes.cancel") }}
                          </button>
                          <button
                            type="button"
                            class="stage-btn"
                            :disabled="busy"
                            @click="saveUnit(item, unit)"
                          >
                            {{ t("ui.memory.notes.save") }}
                          </button>
                        </div>
                      </div>
                    </template>
                    <template v-else>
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
                        <span class="ms-auto flex items-center gap-2">
                          <button
                            type="button"
                            class="hover:text-(--accent-color)"
                            :disabled="busy || noteEditor?.key === item.key"
                            @click="startEditUnit(item, unit)"
                          >
                            {{ t("ui.memory.notes.edit") }}
                          </button>
                          <button
                            type="button"
                            class="hover:text-(--troubled)"
                            :disabled="busy || noteEditor?.key === item.key"
                            @click="removeUnit(item, unit)"
                          >
                            {{ t("ui.memory.notes.delete") }}
                          </button>
                        </span>
                      </div>
                    </template>
                    <details v-if="unit.sourceText" class="mt-1 text-xs text-(--muted)">
                      <summary class="cursor-pointer select-none">
                        {{ t("ui.memory.notes.sourceText") }}
                      </summary>
                      <p class="mt-1 break-words whitespace-pre-wrap">{{ unit.sourceText }}</p>
                    </details>
                  </li>
                </ol>

                <div
                  v-if="unitEditor?.noteKey === item.key && unitEditor?.unitKey === null"
                  class="mt-2 space-y-2 rounded-[3px] border border-dashed border-(--rule) px-3 py-2"
                >
                  <textarea
                    v-model="unitEditor.fact"
                    rows="2"
                    class="glass-input w-full resize-y"
                    :placeholder="t('ui.memory.notes.factLabel')"
                  ></textarea>
                  <input
                    v-model="unitEditor.eventTime"
                    type="text"
                    class="glass-input w-full"
                    :placeholder="t('ui.memory.notes.eventTimeLabel')"
                  />
                  <div class="flex justify-end gap-2">
                    <button
                      type="button"
                      class="stage-btn"
                      :disabled="busy"
                      @click="unitEditor = null"
                    >
                      {{ t("ui.memory.notes.cancel") }}
                    </button>
                    <button
                      type="button"
                      class="stage-btn"
                      :disabled="busy"
                      @click="saveUnit(item)"
                    >
                      {{ t("ui.memory.notes.save") }}
                    </button>
                  </div>
                </div>
                <button
                  v-else
                  type="button"
                  class="stage-btn mt-2"
                  :disabled="busy || noteEditor?.key === item.key"
                  @click="startAddUnit(item)"
                >
                  <Plus :size="13" />
                  {{ t("ui.memory.notes.addUnit") }}
                </button>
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
              <time class="whitespace-nowrap">{{ noteTime(item.note) }}</time>
              <span class="ms-auto flex items-center gap-2">
                <button
                  v-if="noteEditor?.key !== item.key"
                  type="button"
                  class="hover:text-(--accent-color)"
                  :disabled="busy"
                  @click="startEditNote(item)"
                >
                  {{ t("ui.memory.notes.edit") }}
                </button>
                <button
                  type="button"
                  class="hover:text-(--troubled)"
                  :disabled="busy"
                  @click="removeNote(item)"
                >
                  {{ t("ui.memory.notes.delete") }}
                </button>
              </span>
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
import { ChevronDown, NotebookPen, Plus, RefreshCw, Search } from "@lucide/vue";
import type { GameRole } from "@/stores/modules/game/state";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import {
  editGlobalMemoryNote,
  editSaveMemoryNote,
  getRoleMemoryNotes,
  type MemoryNoteView,
  type MemoryUnitView,
  type RoleMemoryNotes,
} from "@/api/services/memory-debug";

interface NoteItem {
  note: MemoryNoteView;
  key: string;
}

const props = defineProps<{ role?: GameRole }>();
const { t } = useI18n();
const dialog = useDialogStore();

// 小纸条的轻微倾斜，悬停时回正
const TILTS = ["-rotate-1", "rotate-[0.7deg]", "-rotate-0.5deg", "rotate-1"] as const;
const tilt = (index: number) => TILTS[index % TILTS.length];

type SourceFilter = "all" | MemoryNoteView["scope"];

const data = ref<RoleMemoryNotes | null>(null);
const loading = ref(false);
const error = ref("");
const actionError = ref("");
const busy = ref(false);
const scope = ref<SourceFilter>("all");
const query = ref("");
const expanded = ref<string | null>(null);

const draft = ref<{ title: string; content: string } | null>(null);
const noteEditor = ref<{ key: string; title: string; body: string } | null>(null);
const unitEditor = ref<{
  noteKey: string;
  unitKey: string | null;
  fact: string;
  eventTime: string;
} | null>(null);

const scopes = computed(() => [
  { key: "all" as const, label: t("ui.memory.notes.scope.all") },
  { key: "save" as const, label: t("ui.memory.notes.scope.save") },
  { key: "global" as const, label: t("ui.memory.notes.scope.global") },
]);

const items = computed<NoteItem[]>(() =>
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

function unitKey(unit: MemoryUnitView) {
  return unit.unitUid !== null ? `uid:${unit.unitUid}` : `id:${unit.unitId}`;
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

function startCreate() {
  actionError.value = "";
  draft.value = { title: "", content: "" };
}

function startEditNote(item: NoteItem) {
  actionError.value = "";
  noteEditor.value = {
    key: item.key,
    title: item.note.title,
    body: item.note.scope === "global" ? (item.note.content ?? "") : item.note.summary,
  };
}

function startAddUnit(item: NoteItem) {
  actionError.value = "";
  unitEditor.value = { noteKey: item.key, unitKey: null, fact: "", eventTime: "" };
}

function startEditUnit(item: NoteItem, unit: MemoryUnitView) {
  actionError.value = "";
  unitEditor.value = {
    noteKey: item.key,
    unitKey: unitKey(unit),
    fact: unit.fact,
    eventTime: unit.eventTime ?? "",
  };
}

function fail(error: unknown) {
  actionError.value = t("ui.memory.notes.opFailed", { error: String(error) });
}

async function run(action: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  actionError.value = "";
  try {
    await action();
    await load();
  } catch (caught) {
    fail(caught);
  } finally {
    busy.value = false;
  }
}

function saveDraft() {
  const value = draft.value;
  if (!value) return;
  const title = value.title.trim();
  const content = value.content.trim();
  if (!title) {
    actionError.value = t("ui.memory.notes.titleRequired");
    return;
  }
  if (!content) {
    actionError.value = t("ui.memory.notes.contentRequired");
    return;
  }
  void run(async () => {
    await editGlobalMemoryNote(props.role!.roleId, { action: "create", title, content });
    draft.value = null;
    noteEditor.value = null;
    unitEditor.value = null;
  });
}

function saveNote(item: NoteItem) {
  const editor = noteEditor.value;
  if (!editor || editor.key !== item.key) return;
  const title = editor.title.trim();
  if (!title) {
    actionError.value = t("ui.memory.notes.titleRequired");
    return;
  }
  const body = editor.body.trim();
  if (item.note.scope === "global" && !body) {
    actionError.value = t("ui.memory.notes.contentRequired");
    return;
  }
  void run(async () => {
    const roleId = props.role!.roleId;
    if (item.note.scope === "global") {
      await editGlobalMemoryNote(roleId, {
        action: "update",
        noteId: item.note.noteId!,
        title,
        content: body,
      });
    } else {
      await editSaveMemoryNote(roleId, {
        action: "rename",
        noteUid: item.note.noteUid!,
        title,
        summary: body,
      });
    }
    noteEditor.value = null;
    unitEditor.value = null;
  });
}

async function removeNote(item: NoteItem) {
  const confirmed = await dialog.confirm(t("ui.memory.notes.confirmDeleteNote"));
  if (!confirmed) return;
  void run(async () => {
    const roleId = props.role!.roleId;
    if (item.note.scope === "global") {
      await editGlobalMemoryNote(roleId, { action: "delete", noteId: item.note.noteId! });
    } else {
      await editSaveMemoryNote(roleId, { action: "delete", noteUid: item.note.noteUid! });
    }
    if (expanded.value === item.key) expanded.value = null;
    noteEditor.value = null;
    unitEditor.value = null;
  });
}

function saveUnit(item: NoteItem, unit?: MemoryUnitView) {
  const editor = unitEditor.value;
  if (!editor || editor.noteKey !== item.key) return;
  const fact = editor.fact.trim();
  if (!fact) {
    actionError.value = t("ui.memory.notes.factRequired");
    return;
  }
  const eventTime = editor.eventTime.trim() || null;
  void run(async () => {
    const roleId = props.role!.roleId;
    if (item.note.scope === "global") {
      const noteId = item.note.noteId!;
      if (unit) {
        await editGlobalMemoryNote(roleId, {
          action: "updateUnit",
          noteId,
          unitId: unit.unitId!,
          fact,
          eventTime,
        });
      } else {
        await editGlobalMemoryNote(roleId, { action: "addUnit", noteId, fact, eventTime });
      }
    } else {
      const noteUid = item.note.noteUid!;
      if (unit) {
        await editSaveMemoryNote(roleId, {
          action: "updateUnit",
          noteUid,
          unitUid: unit.unitUid!,
          fact,
          eventTime,
        });
      } else {
        await editSaveMemoryNote(roleId, { action: "addUnit", noteUid, fact, eventTime });
      }
    }
    unitEditor.value = null;
  });
}

async function removeUnit(item: NoteItem, unit: MemoryUnitView) {
  const confirmed = await dialog.confirm(t("ui.memory.notes.confirmDeleteUnit"));
  if (!confirmed) return;
  void run(async () => {
    const roleId = props.role!.roleId;
    if (item.note.scope === "global") {
      await editGlobalMemoryNote(roleId, {
        action: "deleteUnit",
        noteId: item.note.noteId!,
        unitId: unit.unitId!,
      });
    } else {
      await editSaveMemoryNote(roleId, {
        action: "deleteUnit",
        noteUid: item.note.noteUid!,
        unitUid: unit.unitUid!,
      });
    }
    unitEditor.value = null;
  });
}

async function load() {
  const roleId = props.role?.roleId;
  if (!roleId || loading.value) return;
  loading.value = true;
  error.value = "";
  noteEditor.value = null;
  unitEditor.value = null;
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
