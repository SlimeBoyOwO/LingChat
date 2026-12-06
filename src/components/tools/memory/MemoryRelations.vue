<template>
  <div class="flex min-h-0 flex-1 flex-col gap-3">
    <p v-if="!role" class="py-8 text-sm text-(--muted)">
      {{ t("ui.memory.noRole") }}
    </p>

    <p v-else-if="loading" class="py-8 text-sm text-(--muted)">{{ t("ui.memory.loading") }}</p>

    <template v-else-if="loaded">
      <div class="flex flex-wrap items-center gap-2">
        <p class="min-w-0 flex-1 text-xs leading-relaxed text-(--muted)">
          {{ t("ui.memory.relations.graphHint") }}
        </p>
        <button type="button" class="stage-btn" @click="openNew">
          <Plus :size="15" />
          {{ t("ui.memory.relations.add") }}
        </button>
      </div>

      <div
        v-if="!nodes.length"
        class="flex min-h-40 flex-1 flex-col items-center justify-center gap-3 rounded-xl border border-dashed border-(--rule) px-4 text-center text-sm text-(--muted)"
      >
        <UsersRound :size="30" :stroke-width="1.4" aria-hidden="true" />
        <p>{{ t("ui.memory.relations.empty") }}</p>
      </div>

      <div
        v-else
        ref="viewport"
        class="journal-rules min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] overflow-auto overscroll-contain rounded-xl border border-(--rule)"
      >
        <div
          class="relative mx-auto"
          :style="{ width: graph.width + 'px', height: graph.height + 'px' }"
        >
          <svg
            class="pointer-events-none absolute inset-0"
            aria-hidden="true"
            :width="graph.width"
            :height="graph.height"
          >
            <g
              v-for="edge in edges"
              :key="edge.key"
              :class="edge.weak ? 'text-(--pencil)' : 'text-(--binding)'"
            >
              <path
                :d="edge.d"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                :stroke-dasharray="edge.weak ? '3 5' : undefined"
              />
              <path
                :d="edge.head"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <circle :cx="edge.x" :cy="edge.y" r="2.5" fill="currentColor" />
            </g>
          </svg>

          <div class="absolute flex w-[168px] flex-col items-center" :style="centerStyle">
            <div
              class="relative size-[112px] shrink-0 rounded-full bg-(--slip) shadow-[0_6px_20px_#0f142026]"
            >
              <span
                class="absolute inset-[4px] grid place-items-center overflow-hidden rounded-full"
              >
                <img
                  v-if="centerAvatar"
                  :src="centerAvatar"
                  alt=""
                  class="size-full object-cover"
                  @error="centerBroken = true"
                />
                <span
                  v-else
                  class="font-journal grid size-full place-items-center text-3xl text-(--accent-color)"
                >
                  {{ initial(role.roleName) }}
                </span>
              </span>
              <span
                aria-hidden="true"
                class="pointer-events-none absolute inset-0 rounded-full border-[1.5px] border-(--accent-color) before:absolute before:inset-[3px] before:rounded-full before:border before:border-(--accent-color)"
              ></span>
            </div>
            <div class="mt-2 max-w-full px-2 text-center">
              <strong class="block truncate text-[13px] leading-tight">
                {{ role.roleName }}
              </strong>
              <span class="block text-[10px] leading-tight text-(--muted)">
                {{ t("ui.memory.relations.self") }}
              </span>
            </div>
          </div>

          <button
            v-for="node in nodes"
            :key="node.key"
            type="button"
            class="group absolute grid size-[60px] place-items-center rounded-full bg-(--slip) text-(--ink)"
            :style="nodeStyle(node.index)"
            :title="node.title"
            :aria-label="t('ui.memory.relations.edit', { name: node.label })"
            @click="openEdit(node.index)"
          >
            <span class="absolute inset-[4px] grid place-items-center overflow-hidden rounded-full">
              <img
                v-if="avatarOf(node.target)"
                :src="avatarOf(node.target)"
                alt=""
                class="size-full object-cover"
                @error="markBroken(avatarOf(node.target))"
              />
              <span v-else class="font-journal text-base">{{ initial(node.label) }}</span>
            </span>
            <span
              aria-hidden="true"
              class="pointer-events-none absolute inset-0 rounded-full border-[1.5px] border-(--seal-line-muted) transition-colors group-hover:border-(--accent-color) before:absolute before:inset-[3px] before:rounded-full before:border before:border-(--seal-line-muted) group-hover:before:border-(--accent-color)"
              :class="node.text ? '' : 'before:border-dashed'"
            ></span>
            <span
              class="pointer-events-none absolute w-[112px]"
              :class="labelAlign(node.index)"
              :style="labelStyle(node.index)"
            >
              <strong
                class="block truncate text-[13px] leading-tight font-semibold group-hover:text-(--accent-color)"
              >
                {{ node.label }}
              </strong>
              <span
                v-if="node.affection !== null"
                class="mt-0.5 inline-flex items-center gap-1 text-[11px] leading-none text-(--earned) tabular-nums"
              >
                <Heart :size="10" class="shrink-0" aria-hidden="true" />
                {{ node.affection }}
              </span>
            </span>
          </button>
        </div>
      </div>
    </template>

    <p v-else class="py-8 text-sm text-(--troubled)">
      {{ t("ui.memory.relations.loadFailed") }}
      <span v-if="feedback" class="mt-1 block text-xs break-words">{{ feedback.text }}</span>
    </p>

    <dialog
      ref="detailEl"
      class="fixed inset-0 m-auto max-h-none w-[min(460px,calc(100%-2rem))] max-w-none overflow-visible border-0 bg-transparent p-0 text-(--ink) backdrop:bg-[#181e2080] backdrop:backdrop-blur-[2px]"
      @click.self="closeDetail"
      @keydown.esc.prevent.stop="closeDetail"
      @cancel.stop.prevent="closeDetail"
      @keydown.stop
      @touchstart.stop
      @touchend.stop
      @close="onDetailClosed"
    >
      <article
        v-if="draft"
        class="relation-note max-h-[calc(100dvh-3rem)] scrollbar-thin overflow-y-auto overscroll-contain rounded-sm border border-(--rule) bg-(--note) px-5 pt-6 pb-4 sm:px-7"
      >
        <header class="flex items-start gap-3 border-b border-(--rule) pb-3">
          <span
            class="relative grid size-10 shrink-0 place-items-center overflow-hidden rounded-full border border-current text-(--accent-color)"
            aria-hidden="true"
          >
            <img
              v-if="avatarOf(draft.target)"
              :src="avatarOf(draft.target)"
              alt=""
              class="size-full object-cover"
              @error="markBroken(avatarOf(draft.target))"
            />
            <span v-else class="font-journal text-lg">{{ draftInitial }}</span>
          </span>
          <div class="min-w-0 flex-1">
            <span class="text-xs font-medium text-(--accent-color)">
              {{ t("ui.memory.relations.target") }}
            </span>
            <h3 class="font-journal text-xl leading-tight font-bold break-words">
              {{ draftLabel }}
            </h3>
          </div>
          <button
            type="button"
            autofocus
            class="grid size-8 shrink-0 place-items-center self-start rounded-full text-(--muted) hover:bg-(--ink)/10"
            :aria-label="t('common.close')"
            @click="closeDetail"
          >
            <X :size="18" />
          </button>
        </header>

        <div class="space-y-4 pt-4">
          <label v-if="draft.index === null" class="block">
            <span class="mb-1 block text-sm font-semibold text-(--accent-color)">
              {{ t("ui.memory.relations.target") }}
            </span>
            <select v-model="draft.target" class="glass-input select-dark w-full">
              <option value="">{{ t("ui.memory.relations.choose") }}</option>
              <template v-for="group in draftGroups" :key="group.label">
                <optgroup v-if="group.label" :label="group.label">
                  <option
                    v-for="option in group.options"
                    :key="option.value"
                    :value="option.value"
                    :disabled="option.disabled"
                  >
                    {{ option.label }}
                  </option>
                </optgroup>
                <template v-else>
                  <option
                    v-for="option in group.options"
                    :key="option.value"
                    :value="option.value"
                    :disabled="option.disabled"
                  >
                    {{ option.label }}
                  </option>
                </template>
              </template>
            </select>
          </label>

          <label class="block">
            <span class="mb-1 block text-sm font-semibold text-(--accent-color)">
              {{ t("ui.memory.relations.content") }}
            </span>
            <textarea
              v-model="draft.text"
              rows="4"
              class="glass-input w-full resize-y"
              :placeholder="t('ui.memory.relations.contentPlaceholder')"
            ></textarea>
          </label>

          <label v-if="draftIsPlayer" class="block">
            <span class="mb-1 block text-sm font-semibold text-(--accent-color)">
              {{ t("ui.memory.relations.affectionPlaceholder") }}
            </span>
            <input
              :value="draft.affection ?? ''"
              type="number"
              min="-100"
              max="100"
              class="glass-input w-full"
              :placeholder="t('ui.memory.relations.followCard')"
              @input="setDraftAffection(($event.target as HTMLInputElement).value)"
            />
            <span class="mt-1 block text-xs text-(--muted)">
              {{ t("ui.memory.relations.affectionHint") }}
            </span>
          </label>

          <p
            v-if="feedback"
            class="text-xs"
            :class="feedback.error ? 'text-(--troubled)' : 'text-(--improved)'"
          >
            {{ feedback.text }}
          </p>

          <div class="flex flex-wrap items-center justify-end gap-2 pt-1">
            <button
              v-if="draft.index !== null"
              type="button"
              class="stage-btn text-(--troubled)"
              :disabled="saving"
              @click="removeDraft"
            >
              <Trash2 :size="15" />
              {{ t("ui.memory.relations.remove") }}
            </button>
            <button type="button" class="stage-btn" @click="closeDetail">
              {{ t("common.cancel") }}
            </button>
            <button type="button" class="stage-btn-primary" :disabled="saving" @click="saveDraft">
              <Save :size="15" />
              {{ saving ? t("ui.memory.relations.saving") : t("ui.memory.relations.save") }}
            </button>
          </div>
        </div>
      </article>
    </dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Heart, Plus, Save, Trash2, UsersRound, X } from "@lucide/vue";
import type { GameRole } from "@/stores/modules/game/state";
import type { Character as ApiCharacter } from "@/types";
import { characterGetAll } from "@/api/services/character";
import {
  getRoleRelations,
  listPlayerIdentities,
  roleKey,
  saveRoleRelations,
  type PlayerIdentitySummary,
} from "@/api/services/player-identity";
import {
  useRelationEditor,
  type RelationRow,
  type RelationSelectOption,
  type RelationTargetOption,
} from "@/composables/useRelationEditor";

interface Draft {
  index: number | null;
  target: string;
  text: string;
  affection: number | null;
}

const props = defineProps<{ role?: GameRole; avatarUrl?: string }>();
const { t } = useI18n();

const targetOptions = ref<RelationTargetOption[]>([]);
const avatars = ref(new Map<string, string>());
const brokenAvatars = ref(new Set<string>());
const centerBroken = ref(false);
const { rows, syncRows, fold, foldAffections } = useRelationEditor(targetOptions, (key) =>
  t("ui.memory.relations.missing", { key }),
);

const loading = ref(false);
const loaded = ref(false);
const saving = ref(false);
const feedback = ref<{ error: boolean; text: string } | null>(null);
const detailEl = ref<HTMLDialogElement | null>(null);
const viewport = ref<HTMLDivElement | null>(null);
const draft = ref<Draft | null>(null);

const initial = (value: string) => Array.from(value.trim())[0] || "?";

const labelFor = (target: string) =>
  targetOptions.value.find((item) => item.value === target)?.label ??
  t("ui.memory.relations.missing", { key: target });

const isPlayerKey = (target: string) =>
  targetOptions.value.some((item) => item.value === target && item.kind === "player");

const avatarOf = (target: string) => {
  const src = avatars.value.get(target);
  return src && !brokenAvatars.value.has(src) ? src : "";
};

function markBroken(src: string) {
  if (src) brokenAvatars.value = new Set(brokenAvatars.value).add(src);
}

const centerAvatar = computed(() =>
  props.avatarUrl && !centerBroken.value ? props.avatarUrl : "",
);

watch(
  () => props.avatarUrl,
  () => {
    centerBroken.value = false;
  },
);

const nodes = computed(() =>
  rows.value.map((row, index) => ({
    key: `${index}:${row.target}`,
    index,
    target: row.target,
    label: labelFor(row.target),
    text: row.text.trim(),
    affection: isPlayerKey(row.target) ? (row.affection ?? null) : null,
    title: [labelFor(row.target), row.text.trim()].filter(Boolean).join("\n"),
  })),
);

const NODE_SIZE = 60;
const NODE_RADIUS = NODE_SIZE / 2;
const CENTER_SIZE = 112;
const CENTER_RADIUS = CENTER_SIZE / 2;
const CENTER_BLOCK_WIDTH = 168;
const CENTER_CAPTION = 48;
const LABEL_WIDTH = 112;
const LABEL_HEIGHT = 46;
const LABEL_GAP = 8;
const ARROW_ARM = 7;
const ARROW_SPREAD = 0.5;

// 单圈排布：按节点数量撑开半径，保证相邻节点不会被标签挤在一起。
const layout = computed(() => {
  const total = nodes.value.length;
  if (!total) return [];
  const radius = Math.max(168, (total * 176) / (Math.PI * 2));
  const step = (Math.PI * 2) / total;
  const start = total <= 2 ? 0 : -Math.PI / 2;
  return Array.from({ length: total }, (_, index) => {
    const angle = start + index * step;
    return { x: radius * Math.cos(angle), y: radius * Math.sin(angle) };
  });
});

// 每个节点的方向与标签朝向：横向放置的标签区分左右，纵向的区分上下。
const spots = computed(() =>
  layout.value.map((point) => {
    const length = Math.hypot(point.x, point.y) || 1;
    const ux = point.x / length;
    const uy = point.y / length;
    return { ...point, ux, uy, horizontal: Math.abs(ux) >= 0.45 };
  }),
);

const graph = computed(() => {
  let minX = -CENTER_BLOCK_WIDTH / 2;
  let maxX = CENTER_BLOCK_WIDTH / 2;
  let minY = -CENTER_RADIUS;
  let maxY = CENTER_RADIUS + CENTER_CAPTION;
  for (const spot of spots.value) {
    minX = Math.min(minX, spot.x - NODE_RADIUS);
    maxX = Math.max(maxX, spot.x + NODE_RADIUS);
    minY = Math.min(minY, spot.y - NODE_RADIUS);
    maxY = Math.max(maxY, spot.y + NODE_RADIUS);
    if (spot.horizontal) {
      if (spot.ux > 0) maxX = Math.max(maxX, spot.x + NODE_RADIUS + LABEL_GAP + LABEL_WIDTH);
      else minX = Math.min(minX, spot.x - NODE_RADIUS - LABEL_GAP - LABEL_WIDTH);
      minY = Math.min(minY, spot.y - LABEL_HEIGHT / 2);
      maxY = Math.max(maxY, spot.y + LABEL_HEIGHT / 2);
    } else {
      if (spot.uy < 0) minY = Math.min(minY, spot.y - NODE_RADIUS - 6 - LABEL_HEIGHT);
      else maxY = Math.max(maxY, spot.y + NODE_RADIUS + 6 + LABEL_HEIGHT);
      minX = Math.min(minX, spot.x - LABEL_WIDTH / 2);
      maxX = Math.max(maxX, spot.x + LABEL_WIDTH / 2);
    }
  }
  const pad = 20;
  return {
    width: Math.ceil(maxX - minX + pad * 2),
    height: Math.ceil(maxY - minY + pad * 2),
    centerX: Math.ceil(-minX + pad),
    centerY: Math.ceil(-minY + pad),
  };
});

const centerStyle = computed(() => ({
  left: `${graph.value.centerX - CENTER_BLOCK_WIDTH / 2}px`,
  top: `${graph.value.centerY - CENTER_RADIUS}px`,
}));

function nodeStyle(index: number) {
  const spot = spots.value[index];
  if (!spot) return {};
  return {
    left: `${graph.value.centerX + spot.x}px`,
    top: `${graph.value.centerY + spot.y}px`,
    transform: "translate(-50%, -50%)",
  };
}

function labelStyle(index: number) {
  const spot = spots.value[index];
  if (!spot) return {};
  if (spot.horizontal) {
    return spot.ux > 0
      ? { left: `calc(100% + ${LABEL_GAP}px)`, top: "50%", transform: "translateY(-50%)" }
      : { right: `calc(100% + ${LABEL_GAP}px)`, top: "50%", transform: "translateY(-50%)" };
  }
  return spot.uy < 0
    ? { bottom: "calc(100% + 6px)", left: "50%", transform: "translateX(-50%)" }
    : { top: "calc(100% + 6px)", left: "50%", transform: "translateX(-50%)" };
}

function labelAlign(index: number) {
  const spot = spots.value[index];
  if (!spot) return "";
  return spot.horizontal ? (spot.ux > 0 ? "text-left" : "text-right") : "text-center";
}

const edges = computed(() =>
  spots.value.map((spot, index) => {
    const x1 = graph.value.centerX + spot.ux * (CENTER_RADIUS + 6);
    const y1 = graph.value.centerY + spot.uy * (CENTER_RADIUS + 6);
    const x2 = graph.value.centerX + spot.x - spot.ux * (NODE_RADIUS + 4);
    const y2 = graph.value.centerY + spot.y - spot.uy * (NODE_RADIUS + 4);
    const dx = x2 - x1;
    const dy = y2 - y1;
    const length = Math.hypot(dx, dy) || 1;
    const bend = Math.min(length * 0.16, 30);
    const cx = (x1 + x2) / 2 - (dy / length) * bend;
    const cy = (y1 + y2) / 2 + (dx / length) * bend;
    const tx = x2 - cx;
    const ty = y2 - cy;
    const tangent = Math.hypot(tx, ty) || 1;
    const arm = (angle: number) => {
      const cos = Math.cos(angle);
      const sin = Math.sin(angle);
      const bx = -tx / tangent;
      const by = -ty / tangent;
      return `${x2 + (bx * cos - by * sin) * ARROW_ARM} ${y2 + (bx * sin + by * cos) * ARROW_ARM}`;
    };
    return {
      key: index,
      x: x1,
      y: y1,
      d: `M ${x1} ${y1} Q ${cx} ${cy} ${x2} ${y2}`,
      head: `M ${arm(ARROW_SPREAD)} L ${x2} ${y2} L ${arm(-ARROW_SPREAD)}`,
      weak: !nodes.value[index]?.text,
    };
  }),
);

// 关系较多时整张图会超出可视区，默认把视口落在中心角色上
watch(
  graph,
  () => {
    const element = viewport.value;
    if (!element) return;
    element.scrollLeft = (element.scrollWidth - element.clientWidth) / 2;
    element.scrollTop = (element.scrollHeight - element.clientHeight) / 2;
  },
  { flush: "post" },
);

const draftLabel = computed(() => (draft.value ? labelFor(draft.value.target) : ""));
const draftInitial = computed(() => (draft.value?.target ? initial(draftLabel.value) : "+"));
const draftIsPlayer = computed(() => !!draft.value && isPlayerKey(draft.value.target));

const draftGroups = computed(() => {
  const used = new Set(rows.value.map((row) => row.target).filter(Boolean));
  const groups = new Map<string, RelationSelectOption[]>();
  for (const option of targetOptions.value) {
    const label = option.group ?? "";
    const list = groups.get(label) ?? [];
    list.push({
      label: option.label,
      value: option.value,
      group: option.group,
      disabled: used.has(option.value),
    });
    groups.set(label, list);
  }
  return [...groups.entries()].map(([label, options]) => ({ label, options }));
});

const fetchAllRelationCharacters = async (): Promise<ApiCharacter[]> => {
  const pageSize = 100;
  const first = await characterGetAll(1, pageSize);
  const items = [...first.items];
  const totalPages = Math.min(first.total_pages || 1, 50);
  for (let page = 2; page <= totalPages; page += 1) {
    const next = await characterGetAll(page, pageSize);
    if (!next.items.length) break;
    items.push(...next.items);
  }
  return items;
};

let loadSeq = 0;
async function load() {
  const role = props.role;
  if (!role) return;
  const seq = ++loadSeq;
  loading.value = true;
  feedback.value = null;
  try {
    const [characters, identities] = await Promise.all([
      fetchAllRelationCharacters().catch(() => [] as ApiCharacter[]),
      listPlayerIdentities().catch(() => [] as PlayerIdentitySummary[]),
    ]);
    if (seq !== loadSeq) return;
    const selfFolder = role.character_folder;
    const related = characters.filter(
      (item) => !!item.resource_folder && item.resource_folder !== selfFolder,
    );
    targetOptions.value = [
      ...related.map((item) => ({
        value: roleKey(item.character_id),
        label: item.name,
        group: t("settings.identity.targetAi"),
        kind: "ai" as const,
      })),
      ...identities.map((item) => ({
        value: roleKey(item.role_id),
        label: item.name,
        group: t("settings.identity.targetMe"),
        kind: "player" as const,
      })),
    ];
    avatars.value = new Map(
      related
        .filter((item) => !!item.avatar_path)
        .map((item) => [roleKey(item.character_id), convertFileSrc(item.avatar_path)]),
    );
    const saved = await getRoleRelations(role.roleId);
    if (seq !== loadSeq) return;
    syncRows(saved.relations, saved.affections);
    loaded.value = true;
  } catch (error) {
    if (seq !== loadSeq) return;
    loaded.value = false;
    feedback.value = { error: true, text: String(error) };
  } finally {
    if (seq === loadSeq) loading.value = false;
  }
}

async function showDetail() {
  feedback.value = null;
  await nextTick();
  if (detailEl.value && !detailEl.value.open) detailEl.value.showModal();
}

function openEdit(index: number) {
  const row = rows.value[index];
  if (!row) return;
  draft.value = {
    index,
    target: row.target,
    text: row.text,
    affection: row.affection ?? null,
  };
  void showDetail();
}

function openNew() {
  draft.value = { index: null, target: "", text: "", affection: null };
  void showDetail();
}

function closeDetail() {
  detailEl.value?.close();
}

function onDetailClosed() {
  draft.value = null;
  feedback.value = null;
}

function setDraftAffection(value: string) {
  if (!draft.value) return;
  const parsed = Number(value);
  draft.value.affection =
    value.trim() === "" || Number.isNaN(parsed)
      ? null
      : Math.min(100, Math.max(-100, Math.round(parsed)));
}

async function persist(): Promise<boolean> {
  const role = props.role;
  if (!role) return false;
  saving.value = true;
  feedback.value = null;
  try {
    await saveRoleRelations(role.roleId, fold(), foldAffections());
    feedback.value = { error: false, text: t("ui.memory.relations.saved") };
    return true;
  } catch (error) {
    feedback.value = {
      error: true,
      text: `${t("ui.memory.relations.saveFailed")}: ${
        typeof error === "string" ? error : String(error)
      }`,
    };
    return false;
  } finally {
    saving.value = false;
  }
}

async function saveDraft() {
  const current = draft.value;
  if (!current || saving.value) return;
  if (!current.target) {
    feedback.value = { error: true, text: t("ui.memory.relations.choose") };
    return;
  }
  if (current.index === null && rows.value.some((row) => row.target === current.target)) {
    feedback.value = { error: true, text: t("ui.memory.relations.duplicate") };
    return;
  }
  const next: RelationRow = {
    target: current.target,
    text: current.text.trim(),
    affection: isPlayerKey(current.target) ? current.affection : null,
  };
  if (current.index === null) rows.value.push(next);
  else rows.value[current.index] = next;
  if (await persist()) closeDetail();
}

async function removeDraft() {
  const current = draft.value;
  if (!current || saving.value) return;
  if (current.index !== null) rows.value.splice(current.index, 1);
  if (await persist()) closeDetail();
}

watch(() => props.role?.roleId, load, { immediate: true });
</script>

<style scoped>
.relation-note {
  box-shadow:
    0 2px var(--edge),
    1px 10px 30px #22251c3d;
}
</style>
