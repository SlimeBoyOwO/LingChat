<template>
  <div
    class="glass-stage flex h-full justify-center text-(--ink)"
    :class="{ 'glass-stage-light': light }"
  >
    <div
      v-if="!parsed.blocks.length"
      class="flex flex-1 items-center justify-center px-6 text-center"
    >
      <div>
        <History :size="36" :stroke-width="1.4" class="mx-auto text-(--muted)" />
        <p class="mt-4 text-lg text-(--muted)">{{ $t("settings.history.empty") }}</p>
      </div>
    </div>

    <GlassSplit
      v-else
      ref="split"
      class="max-w-[1240px]"
      side="right"
      collapsible-index
      :index-collapsed="!indexOpen"
      :title="$t('settings.history.title')"
      :pane="uiStore.isNarrowScreen ? (narrowView === 'menu' ? 'index' : 'main') : undefined"
    >
      <template #lead>
        <History :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
      </template>

      <template #actions>
        <button
          type="button"
          class="stage-icon-btn aria-pressed:bg-(--slip) aria-pressed:text-(--stage-accent)"
          :aria-pressed="indexOpen"
          :title="$t('settings.history.search')"
          @click="indexOpen ? closeIndex() : openIndex()"
        >
          <Search :size="17" />
        </button>
      </template>

      <template #index>
        <div ref="indexPanel" class="space-y-3 md:pt-3">
          <div class="flex items-center gap-1">
            <label class="relative block min-w-0 flex-1">
              <Search
                :size="15"
                class="pointer-events-none absolute start-3 top-1/2 -translate-y-1/2 text-(--muted)"
              />
              <input
                ref="searchInput"
                v-model="query"
                type="text"
                class="stage-field py-2 ps-9 pe-8"
                :placeholder="$t('settings.history.search')"
                @keydown.enter.prevent="goHit(hitIndex + ($event.shiftKey ? 1 : -1))"
                @keydown.esc.stop="closeIndex"
              />
              <button
                v-if="query"
                type="button"
                class="absolute end-1.5 top-1/2 grid size-6 -translate-y-1/2 place-items-center rounded-full text-(--muted) hover:text-(--ink)"
                @click="query = ''"
              >
                <X :size="14" />
              </button>
            </label>
            <button
              v-if="uiStore.isNarrowScreen"
              type="button"
              class="stage-icon-btn"
              :aria-label="$t('common.close')"
              @click="closeIndex"
            >
              <X :size="18" />
            </button>
          </div>
          <div v-if="speakers.length > 1" class="stage-segment">
            <button type="button" :aria-pressed="filterKey === ''" @click="filterKey = ''">
              {{ $t("settings.history.all") }}
            </button>
            <button
              v-for="s in speakers"
              :key="s.key"
              type="button"
              :aria-pressed="filterKey === s.key"
              @click="filterKey = s.key"
            >
              {{ s.label }}
            </button>
          </div>
        </div>

        <!-- 搜索结果 -->
        <template v-if="needle">
          <div class="mt-4 flex items-center justify-between px-1 text-xs text-(--muted)">
            <span v-if="!hits.length">{{ $t("settings.history.noHits") }}</span>
            <span v-else-if="hits[hitIndex]" class="tabular-nums"
              >{{ hitIndex + 1 }} / {{ hits.length }}</span
            >
            <span v-else>{{ $t("settings.history.hitCount", { n: hits.length }) }}</span>
            <span v-if="hits.length" class="flex gap-0.5">
              <button
                type="button"
                class="stage-icon-btn size-7"
                :title="$t('settings.history.newerHit')"
                @click="stepHit(1)"
              >
                <ChevronUp :size="16" />
              </button>
              <button
                type="button"
                class="stage-icon-btn size-7"
                :title="$t('settings.history.olderHit')"
                @click="stepHit(-1)"
              >
                <ChevronDown :size="16" />
              </button>
            </span>
          </div>
          <nav class="mt-1 flex flex-col gap-0.5">
            <button
              v-for="item in visibleHits"
              :key="item.hit.line.absIndex"
              type="button"
              class="stage-nav-item flex-col items-start gap-0.5 py-2"
              :aria-current="item.index === hitIndex ? 'page' : undefined"
              @click="goHit(item.index)"
            >
              <span class="text-xs font-normal text-(--muted)">
                {{ item.hit.block.name || $t("settings.history.narration") }}
              </span>
              <span class="line-clamp-2 text-sm font-normal text-(--ink)/85">
                <HitText :text="snippet(item.hit.text)" />
              </span>
            </button>
          </nav>
        </template>

        <!-- 轮次目录 -->
        <nav
          v-else
          ref="roundNav"
          class="mt-4 flex flex-col gap-0.5 border-t border-(--rule) pt-3"
          :aria-label="$t('settings.history.rounds')"
        >
          <button
            v-for="round in indexRounds"
            :key="round.index"
            type="button"
            class="stage-nav-item py-2"
            :data-index-round="round.index"
            :aria-current="activeRound === round.index ? 'page' : undefined"
            @click="jumpToRound(round.index)"
          >
            <span class="w-6 shrink-0 text-end text-xs font-normal tabular-nums opacity-70">{{
              round.index || ""
            }}</span>
            <span class="truncate">{{ round.title }}</span>
          </button>
        </nav>
      </template>

      <div class="[overflow-anchor:none]">
        <section
          v-for="(sec, secIndex) in sections"
          :key="sec.round.index"
          :data-round="sec.round.index"
        >
          <!-- 轮次分隔线，回溯按钮常驻；最顶上的一轮上方没有台词，不画分隔线和回溯 -->
          <div
            v-if="secIndex > 0 && sec.head && sec.round.index > 0"
            class="flex items-center gap-3 pt-5 pb-3 text-xs text-(--muted)"
          >
            <span class="h-px flex-1 bg-linear-to-r from-transparent via-(--rule) to-transparent" />
            <!-- 剧本模式下隐藏编辑与回溯。TODO+shadow01a：剧本模式的回溯太麻烦了，我们先放放。 -->
            <button
              v-if="sec.round.seq !== undefined && !gameStore.runningScript"
              type="button"
              class="inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-sm transition hover:bg-(--stage-accent)/15 hover:text-(--stage-accent)"
              :title="$t('settings.history.editTip')"
              @click="openEdit(sec.round.seq)"
            >
              <Pencil :size="16" /> {{ $t("settings.history.edit") }}
            </button>
            <button
              v-if="sec.round.seq !== undefined && !gameStore.runningScript"
              type="button"
              class="inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-sm transition hover:bg-red-400/15 hover:text-red-300"
              :title="$t('settings.history.backtrackTip')"
              @click="handleBacktrack(sec.round.seq)"
            >
              <Undo2 :size="16" /> {{ $t("settings.history.backtrack") }}
            </button>
          </div>

          <div class="space-y-4">
            <template v-for="block in sec.blocks" :key="block.key">
              <!-- 玩家发言 -->
              <div
                v-if="block.kind === 'player'"
                class="border-s-2 border-(--stage-accent)/60 ps-3.5"
              >
                <div class="mb-0.5 text-xs font-semibold text-(--muted)">{{ block.name }}</div>
                <p
                  v-for="line in block.lines"
                  :key="line.absIndex"
                  :data-line="line.absIndex"
                  class="text-[15px] leading-relaxed wrap-break-word whitespace-pre-wrap text-(--ink)/80"
                >
                  <HitText :text="line.segments[0].text" :current="isCurrentHit(line)" />
                </p>
              </div>

              <!-- 旁白 -->
              <div
                v-else-if="block.kind === 'narration'"
                class="mx-auto flex max-w-[36em] items-center gap-3 text-(--muted)"
              >
                <span class="h-px w-6 shrink-0 bg-(--rule)" />
                <div
                  class="min-w-0 flex-1 space-y-1 text-center text-[15px] leading-relaxed italic"
                >
                  <template v-for="line in block.lines" :key="line.absIndex">
                    <p
                      v-for="(seg, k) in line.segments"
                      :key="k"
                      :data-line="k === 0 ? line.absIndex : undefined"
                      class="wrap-break-word whitespace-pre-wrap"
                    >
                      <HitText :text="seg.text" :current="isCurrentHit(line)" />
                    </p>
                  </template>
                </div>
                <span class="h-px w-6 shrink-0 bg-(--rule)" />
              </div>

              <!-- 角色台词 -->
              <div v-else>
                <div class="mb-1 text-[17px] font-semibold" :style="{ color: nameColor(block) }">
                  {{ block.name }}
                </div>

                <div v-if="block.thinking" class="mb-1.5">
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 text-sm text-(--muted) transition-colors hover:text-(--ink)"
                    @click="toggleThinking(block.key)"
                  >
                    <ChevronRight
                      :size="16"
                      class="transition-transform"
                      :class="{ 'rotate-90': expandedThinking.has(block.key) }"
                    />
                    {{
                      $t("settings.history.thinking", {
                        count: block.thinking.length.toLocaleString(),
                      })
                    }}
                  </button>
                  <div
                    class="grid transition-[grid-template-rows] duration-200 ease-out"
                    :class="expandedThinking.has(block.key) ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]'"
                  >
                    <div class="min-h-0 overflow-hidden">
                      <div
                        class="mt-1.5 max-h-64 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] overflow-y-auto rounded-lg border border-dashed border-(--rule) px-3.5 py-2.5 text-sm leading-relaxed whitespace-pre-wrap text-(--muted)"
                      >
                        {{ block.thinking }}
                      </div>
                    </div>
                  </div>
                </div>

                <!-- 点台词本身即可播放语音 -->
                <div
                  v-for="line in block.lines"
                  :key="line.absIndex"
                  :data-line="line.absIndex"
                  class="group/line -mx-2.5 flex items-start gap-2 rounded-lg px-2.5 py-1 transition-colors"
                  :class="
                    playingLine === line.absIndex
                      ? 'bg-(--stage-accent)/12'
                      : line.audioFile
                        ? 'cursor-pointer hover:bg-white/5'
                        : ''
                  "
                  :title="line.audioFile ? $t('settings.history.playVoice') : undefined"
                  @click="onLineClick(line)"
                >
                  <div class="min-w-0 flex-1">
                    <p
                      v-for="(seg, k) in line.segments"
                      :key="k"
                      class="wrap-break-word whitespace-pre-wrap"
                      :class="
                        seg.type === 'action'
                          ? 'ps-3 text-sm leading-relaxed text-(--muted) italic'
                          : 'text-[17px] leading-[1.85]'
                      "
                    >
                      <template v-if="seg.type === 'action'">
                        <HitText :text="seg.text" :current="isCurrentHit(line)" />
                      </template>
                      <template v-else
                        >「<HitText :text="seg.text" :current="isCurrentHit(line)" />」</template
                      >
                      <span
                        v-if="k === line.emotionAt"
                        class="ms-2 text-xs text-(--muted) not-italic"
                        >· {{ line.emotion }}</span
                      >
                    </p>
                  </div>

                  <span
                    v-if="line.audioFile"
                    class="mt-1.5 grid size-6 shrink-0 place-items-center transition-colors group-hover/line:text-(--stage-accent)"
                    :class="
                      playingLine === line.absIndex ? 'text-(--stage-accent)' : 'text-(--muted)'
                    "
                  >
                    <span v-if="playingLine === line.absIndex" class="flex h-3.5 items-end gap-0.5">
                      <i
                        v-for="n in 3"
                        :key="n"
                        class="h-full w-0.75 animate-[history-eq_0.9s_ease-in-out_infinite] rounded-full bg-current"
                        :style="{ animationDelay: `${n * 0.15}s` }"
                      />
                    </span>
                    <Volume2 v-else :size="15" />
                  </span>
                  <button
                    v-else-if="line.lineSeq !== undefined"
                    type="button"
                    class="mt-1 grid size-7 shrink-0 place-items-center rounded-full text-(--muted) opacity-0 transition group-hover/line:opacity-100 hover:bg-white/10 hover:text-(--ink) focus-visible:opacity-100 disabled:cursor-wait disabled:opacity-100 pointer-coarse:opacity-100"
                    :title="$t('settings.history.generateVoice')"
                    :disabled="generatingVoice.has(line.lineSeq)"
                    @click.stop="generateVoice(line)"
                  >
                    <LoaderCircle
                      v-if="generatingVoice.has(line.lineSeq)"
                      :size="15"
                      class="animate-spin"
                    />
                    <AudioLines v-else :size="15" />
                  </button>
                </div>
              </div>
            </template>
          </div>
        </section>

        <!-- 滚离底部时浮出的回到最新按钮 -->
        <div class="pointer-events-none sticky bottom-2 h-0">
          <Transition
            enter-active-class="transition duration-200"
            leave-active-class="transition duration-150"
            enter-from-class="translate-y-2 opacity-0"
            leave-to-class="translate-y-2 opacity-0"
          >
            <button
              v-if="showLatest"
              type="button"
              class="pointer-events-auto absolute end-0 bottom-0 grid size-9 place-items-center rounded-full border border-(--rule) bg-(--note) text-(--ink) shadow-lg backdrop-blur transition-colors hover:border-(--stage-accent)/60 hover:text-(--stage-accent)"
              :aria-label="$t('settings.history.backToLatest')"
              @click="scrollToBottom"
            >
              <ArrowDown :size="16" />
            </button>
          </Transition>
        </div>
      </div>
    </GlassSplit>

    <audio ref="audioRef" @ended="playingLine = null" @error="playingLine = null"></audio>

    <!-- 台词编辑：固定尺寸，内容区内部滚动 -->
    <Teleport to="body">
      <div
        v-if="editState"
        class="glass-stage fixed inset-0 z-9999 flex items-center justify-center p-4"
        :class="{ 'glass-stage-light': light }"
        @click="closeEdit"
      >
        <div class="absolute inset-0 bg-black/60 backdrop-blur-sm"></div>
        <div
          class="relative z-10 flex h-[540px] max-h-[85vh] w-[680px] max-w-[92vw] flex-col overflow-hidden rounded-2xl border border-(--rule) bg-(--note) text-(--ink) shadow-2xl"
          @click.stop
        >
          <div
            class="flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] space-y-3 overflow-y-auto p-5"
          >
            <!-- 玩家发言 -->
            <div>
              <div class="mb-1 text-xs font-semibold text-(--muted)">
                {{ editState.playerName }}
              </div>
              <textarea
                v-model="editState.player"
                rows="2"
                class="stage-field resize-none"
                :placeholder="$t('settings.history.editPlayer')"
              ></textarea>
            </div>

            <!-- 角色台词：左侧情感，右侧台词与动作 -->
            <div
              v-for="line in visibleEditLines"
              :key="line.key"
              class="flex items-stretch gap-2.5"
              :class="{ 'opacity-40': line.deleted }"
            >
              <div class="relative w-24 shrink-0">
                <button
                  type="button"
                  class="absolute -start-1.5 -top-1.5 z-10 grid size-4 place-items-center rounded-full text-white shadow transition-colors"
                  :class="line.deleted ? 'bg-(--improved)' : 'bg-red-500 hover:bg-red-400'"
                  :title="
                    line.deleted
                      ? $t('settings.history.editRestoreLine')
                      : $t('settings.history.editDeleteLine')
                  "
                  @click="toggleEditLineDeleted(line)"
                >
                  <X v-if="!line.deleted" :size="10" :stroke-width="3" />
                  <RotateCcw v-else :size="10" :stroke-width="3" />
                </button>
                <input
                  v-model="line.emotion"
                  type="text"
                  class="stage-field h-full w-full px-2 py-1.5 text-center text-sm"
                  :placeholder="$t('settings.history.editEmotion')"
                />
              </div>
              <div class="min-w-0 flex-1 space-y-1.5">
                <div
                  class="truncate text-xs font-semibold"
                  :style="{ color: roleColor(line.roleId) }"
                >
                  {{ line.name || $t("settings.history.mysteryVoice") }}
                </div>
                <textarea
                  v-model="line.content"
                  rows="2"
                  class="stage-field resize-none"
                  :placeholder="$t('settings.history.editContent')"
                ></textarea>
                <input
                  v-model="line.action"
                  type="text"
                  class="stage-field px-3 py-1.5 text-sm"
                  :placeholder="$t('settings.history.editAction')"
                />
              </div>
            </div>

            <button
              type="button"
              class="flex w-full items-center justify-center gap-1.5 rounded-lg border border-dashed border-(--rule) py-2 text-sm text-(--muted) transition-colors hover:border-(--stage-accent)/60 hover:text-(--stage-accent)"
              @click="addEditLine"
            >
              <Plus :size="16" /> {{ $t("settings.history.editAddLine") }}
            </button>
          </div>

          <div class="flex items-center gap-3 border-t border-(--rule) px-5 py-3">
            <p v-if="editError" role="alert" class="min-w-0 flex-1 truncate text-sm text-red-400">
              {{ editError }}
            </p>
            <div class="ms-auto flex shrink-0 items-center gap-2">
              <button
                type="button"
                class="inline-flex items-center justify-center gap-1.5 rounded-lg border border-(--rule) px-3 py-1.5 text-sm text-(--muted) transition-colors hover:bg-(--slip) hover:text-(--ink)"
                @click="closeEdit"
              >
                {{ $t("settings.history.editCancel") }}
              </button>
              <button
                type="button"
                class="stage-btn-primary"
                :disabled="editSaving"
                @click="saveEdit"
              >
                <LoaderCircle v-if="editSaving" :size="15" class="animate-spin" />
                {{ $t("settings.history.editSave") }}
              </button>
            </div>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import {
  computed,
  Fragment,
  h,
  nextTick,
  onBeforeUnmount,
  ref,
  useTemplateRef,
  watch,
  type FunctionalComponent,
} from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDown,
  AudioLines,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  History,
  LoaderCircle,
  Pencil,
  Plus,
  RotateCcw,
  Search,
  Undo2,
  Volume2,
  X,
} from "@lucide/vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import { useGameStore } from "@/stores/modules/game";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useDialogStore } from "@/stores/modules/ui/dialog";
import { convertInitLines, stripSystemBraces } from "@/stores/modules/game/actions";
import { eventQueue } from "@/core/events/event-queue";
import { getVoiceAudio, type GameLineInit } from "@/api/services/game-info";
import { hkify } from "@/locales";

// 主页面固定深色玻璃；桌宠设置窗口按自身明暗主题传入 light
withDefaults(defineProps<{ light?: boolean }>(), { light: false });

type Kind = "player" | "character" | "narration";

interface Segment {
  type: "dialogue" | "action";
  text: string;
}

interface LineEntry {
  segments: Segment[];
  audioFile?: string;
  emotion?: string;
  /** 情绪标签跟在第几段之后；-1 表示不显示（与块内上一句情绪相同） */
  emotionAt: number;
  /** 该台词在 dialogHistory 中的绝对下标（生成语音后写回、定位用） */
  absIndex: number;
  /** AI 台词全局序号（0-based，供后端定位台词；与后端 Assistant 行计数一致） */
  lineSeq?: number;
}

/** 同一轮内同一说话人的连续台词 */
interface HistoryBlock {
  key: number;
  kind: Kind;
  name: string;
  roleId?: number | null;
  round: number;
  lines: LineEntry[];
  /** 块内最后一条非空思考链 */
  thinking?: string;
}

/** 轮次：玩家每发一句开启新一轮，第 0 轮为开场 */
interface Round {
  index: number;
  title: string;
  /** 回溯用的玩家消息序号 */
  seq?: number;
}

/** 打开弹窗时的一条角色台词 */
interface EditCharacterLine {
  key: number;
  name: string;
  roleId: number | null;
  emotion: string;
  content: string;
  action: string;
  /** 打开弹窗时的正文；未改动则不回传，避免剥掉原文里的大括号内容 */
  original: string;
  originalEmotion: string;
  originalAction: string;
  /** 删除只置标记、不从数组移除，保证提交顺序始终对应本轮原有台词的顺序 */
  deleted: boolean;
  /** 是否是本弹窗新增的台词 */
  added: boolean;
}

interface EditRoundState {
  seq: number;
  playerName: string;
  player: string;
  playerOriginal: string;
  lines: EditCharacterLine[];
}

const gameStore = useGameStore();
const uiStore = useUIStore();
const dialogStore = useDialogStore();
const { t, locale } = useI18n();
const audioRef = ref<HTMLAudioElement>();
const split = useTemplateRef<InstanceType<typeof GlassSplit>>("split");
const roundNav = useTemplateRef<HTMLElement>("roundNav");
const indexPanel = useTemplateRef<HTMLElement>("indexPanel");
const searchInput = useTemplateRef<HTMLInputElement>("searchInput");

const narrationNames = new Set(["", "旁白", "系统", "Narrator", "System"]);
const ACTION_RE = /（[^）]*）/;
const ROLE_COLORS = [
  "var(--rose)",
  "var(--earned)",
  "var(--improved)",
  "var(--cool)",
  "var(--binding)",
  "var(--troubled)",
];
const INITIAL_BLOCKS = 60;
const LOAD_STEP = 40;
const HIT_LIMIT = 200;

/** 窄屏下目录与正文分屏显示 */
const narrowView = ref<"menu" | "main">("main");

// 历史记录按轮次与说话人分块。lineSeq 镜像后端 generate_line_voice 的计数规则：只数 type=reply、
// 有正文且关联了角色的行；无角色的行（工具调用回填）跳过，避免实时与重载后计数漂移
const parsed = computed(() => {
  const blocks: HistoryBlock[] = [];
  const rounds: Round[] = [{ index: 0, title: t("settings.history.opening") }];
  let seq = 0;

  gameStore.dialogHistory.forEach((msg, absIndex) => {
    if (!msg.content || msg.content.trim() === "") return;
    const lineSeq = msg.type === "reply" && msg.senderRoleId != null ? seq++ : undefined;
    // 玩家侧记录可能是系统注入的提示，大括号内容一律不显示，剥完为空则整条跳过
    const content = msg.type === "message" ? stripSystemBraces(msg.content) : msg.content;
    if (!content) return;
    const isPlayer = msg.type === "message" && !narrationNames.has(msg.displayName || "-");
    if (isPlayer) rounds.push({ index: rounds.length, title: hkify(content) });
    const round = rounds[rounds.length - 1];
    if (round.seq === undefined && typeof msg.userMessageSeq === "number") {
      round.seq = msg.userMessageSeq;
    }

    const kind: Kind = isPlayer
      ? "player"
      : narrationNames.has(msg.displayName || "")
        ? "narration"
        : "character";
    const name =
      kind === "narration"
        ? ""
        : msg.displayName ||
          (isPlayer
            ? gameStore.userName || gameStore.mainRole?.roleName || t("settings.history.you")
            : t("settings.history.mysteryVoice"));

    // 用户输入不做（…）动作切分，原样显示
    const segments: Segment[] = isPlayer
      ? [{ type: "dialogue", text: hkify(content) }]
      : locale.value === "ja" && msg.ttsText
        ? [{ type: "dialogue", text: msg.ttsText }]
        : parseSegments(hkify(content), hkify(msg.motionText), kind === "narration");

    const emotion = kind === "character" && msg.emotion ? hkify(msg.emotion) : undefined;
    const entry: LineEntry = {
      segments,
      audioFile: msg.audioFile,
      emotion,
      emotionAt: -1,
      absIndex,
      lineSeq,
    };

    const last = blocks[blocks.length - 1];
    const sameBlock =
      last && last.round === round.index && last.kind === kind && last.name === name;
    if (emotion && (!sameBlock || last.lines[last.lines.length - 1].emotion !== emotion)) {
      let at = segments.length - 1;
      while (at > 0 && segments[at].type !== "dialogue") at--;
      entry.emotionAt = segments[at]?.type === "dialogue" ? at : segments.length - 1;
    }
    if (sameBlock) {
      if (msg.thinking) last.thinking = msg.thinking;
      last.lines.push(entry);
    } else {
      blocks.push({
        key: absIndex,
        kind,
        name,
        roleId: msg.senderRoleId,
        round: round.index,
        lines: [entry],
        thinking: msg.thinking,
      });
    }
  });

  return { blocks, rounds };
});

function stripTrailPeriod(text: string): string {
  return text.replace(/[。]+$/, "");
}

function parseSegments(
  raw: string,
  actionPart: string | undefined,
  isNarration: boolean,
): Segment[] {
  const segments: Segment[] = [];
  let remaining = raw;
  let match: RegExpExecArray | null;

  while ((match = ACTION_RE.exec(remaining)) !== null) {
    if (match.index > 0) {
      let text = remaining.substring(0, match.index);
      if (!isNarration) text = stripTrailPeriod(text);
      if (text.trim()) segments.push({ type: "dialogue", text });
    }
    remaining = remaining.substring(match.index + match[0].length);
  }

  remaining = remaining.trim();
  if (remaining) {
    if (!isNarration) remaining = stripTrailPeriod(remaining);
    segments.push({ type: "dialogue", text: remaining });
  }

  if (actionPart) {
    segments.push({ type: "action", text: actionPart });
  }

  return segments;
}

/** 主角用主题色，其余角色按 ID 取固定颜色 */
function roleColor(id?: number | null) {
  if (id == null || id === gameStore.mainRoleId || gameStore.mainRoleId < 0) {
    return "var(--stage-accent)";
  }
  return ROLE_COLORS[Math.abs(id) % ROLE_COLORS.length];
}

function nameColor(block: HistoryBlock) {
  return roleColor(block.roleId);
}

// --- 说话人筛选 ---
const filterKey = ref("");

const speakers = computed(() => {
  const list: { key: string; label: string }[] = [];
  const seen = new Set<string>();
  for (const block of parsed.value.blocks) {
    if (block.kind === "narration") continue;
    const key = block.kind === "player" ? "player" : `c:${block.name}`;
    if (seen.has(key)) continue;
    seen.add(key);
    list.push({ key, label: block.name });
  }
  return list;
});

const filteredBlocks = computed(() => {
  const key = filterKey.value;
  if (!key) return parsed.value.blocks;
  return parsed.value.blocks.filter((b) =>
    key === "player" ? b.kind === "player" : b.kind === "character" && `c:${b.name}` === key,
  );
});

const indexRounds = computed(() => {
  const present = new Set(filteredBlocks.value.map((b) => b.round));
  // 轮次目录同样倒序，最新一轮在最上面
  return parsed.value.rounds.filter((r) => present.has(r.index)).reverse();
});

watch(speakers, (list) => {
  if (filterKey.value && !list.some((s) => s.key === filterKey.value)) filterKey.value = "";
});

// --- 渐进渲染：先渲染最近的块，滚到顶部再向前补 ---
const renderCount = ref(INITIAL_BLOCKS);
const renderStart = computed(() => Math.max(0, filteredBlocks.value.length - renderCount.value));

const sections = computed(() => {
  const list = filteredBlocks.value;
  const heads = new Map<number, number>();
  list.forEach((b, i) => {
    if (!heads.has(b.round)) heads.set(b.round, i);
  });
  const out: { round: Round; head: boolean; blocks: HistoryBlock[] }[] = [];
  for (let i = renderStart.value; i < list.length; i++) {
    const block = list[i];
    let sec = out[out.length - 1];
    if (!sec || sec.round.index !== block.round) {
      sec = {
        round: parsed.value.rounds[block.round],
        head: heads.get(block.round) === i,
        blocks: [],
      };
      out.push(sec);
    }
    sec.blocks.push(block);
  }
  return out;
});

// --- 搜索 ---
/** 默认单栏阅读，点标题栏的搜索按钮才展开左侧搜索与目录 */
const indexOpen = ref(false);
const query = ref("");

async function openIndex() {
  indexOpen.value = true;
  narrowView.value = "menu";
  await nextTick();
  searchInput.value?.focus();
  // 打开时从顶部开始，不跟随当前阅读轮次
  const aside = indexPanel.value?.parentElement;
  if (aside) aside.scrollTop = 0;
}

function closeIndex() {
  indexOpen.value = false;
  query.value = "";
}
const needle = computed(() => query.value.trim().toLowerCase());

// 查询变化时回到顶部，结果列表始终从最新一条开始
watch(needle, async () => {
  await nextTick();
  const aside = indexPanel.value?.parentElement;
  if (aside) aside.scrollTop = 0;
});

const hits = computed(() => {
  if (!needle.value) return [];
  const out: { block: HistoryBlock; line: LineEntry; text: string }[] = [];
  for (const block of filteredBlocks.value) {
    for (const line of block.lines) {
      const text = line.segments.map((s) => s.text).join(" ");
      if (text.toLowerCase().includes(needle.value)) out.push({ block, line, text });
    }
  }
  return out;
});
const hitOffset = computed(() => Math.max(0, hits.value.length - HIT_LIMIT));
/** 命中按时间倒序展示：只保留最近的若干条，最新在前 */
const visibleHits = computed(() =>
  hits.value
    .slice(hitOffset.value)
    .map((hit, i) => ({ hit, index: hitOffset.value + i }))
    .reverse(),
);
/** 当前选中的搜索结果；等于结果数表示尚未选中，回车先跳到最近一条 */
const hitIndex = ref(0);

watch(hits, (list) => {
  hitIndex.value = list.length;
});

function isCurrentHit(line: LineEntry) {
  return hits.value[hitIndex.value]?.line.absIndex === line.absIndex;
}

function splitHit(text: string) {
  const n = needle.value;
  if (!n) return [{ text, hit: false }];
  const lower = text.toLowerCase();
  const parts: { text: string; hit: boolean }[] = [];
  let from = 0;
  let pos = lower.indexOf(n);
  while (pos !== -1) {
    if (pos > from) parts.push({ text: text.slice(from, pos), hit: false });
    parts.push({ text: text.slice(pos, pos + n.length), hit: true });
    from = pos + n.length;
    pos = lower.indexOf(n, from);
  }
  if (from < text.length) parts.push({ text: text.slice(from), hit: false });
  return parts;
}

const HitText: FunctionalComponent<{ text: string; current?: boolean }> = (props) =>
  h(
    Fragment,
    splitHit(props.text).map((part) =>
      part.hit
        ? h(
            "mark",
            {
              class: props.current
                ? "rounded-sm bg-(--earned) px-0.5 text-(--on-seal)"
                : "rounded-sm bg-(--earned)/30 px-0.5 text-inherit",
            },
            part.text,
          )
        : part.text,
    ),
  );

function snippet(text: string) {
  const start = Math.max(0, text.toLowerCase().indexOf(needle.value) - 10);
  return (start > 0 ? "…" : "") + text.slice(start, start + 48);
}

function goHit(index: number) {
  const total = hits.value.length;
  if (!total) return;
  hitIndex.value = ((index % total) + total) % total;
  const hit = hits.value[hitIndex.value];
  void reveal(
    filteredBlocks.value.indexOf(hit.block),
    `[data-line="${hit.line.absIndex}"]`,
    "center",
  );
}

/** 在命中列表里前后移动；尚未选中时先落到对应方向的最远端 */
function stepHit(dir: -1 | 1) {
  const total = hits.value.length;
  if (!total) return;
  if (hitIndex.value >= total) {
    goHit(dir > 0 ? total - 1 : 0);
    return;
  }
  goHit(hitIndex.value + dir);
}

// --- 滚动与定位 ---
const activeRound = ref(0);
const showLatest = ref(false);
let nearBottom = true;
let loadingEarlier = false;
let frame = 0;

const bodyEl = computed(() => split.value?.body ?? null);

async function loadEarlier() {
  const el = bodyEl.value;
  if (!el || loadingEarlier || renderStart.value === 0) return;
  loadingEarlier = true;
  const prevHeight = el.scrollHeight;
  const prevTop = el.scrollTop;
  renderCount.value += LOAD_STEP;
  await nextTick();
  el.scrollTop = prevTop + (el.scrollHeight - prevHeight);
  loadingEarlier = false;
}

function syncScrollState() {
  const el = bodyEl.value;
  if (!el) return;
  const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
  nearBottom = distance < 120;
  showLatest.value = distance > 400;
  if (el.scrollTop < 120) void loadEarlier();

  // 以正文顶部下方一点为基准线，取最后一个越过基准线的轮次
  const line = el.getBoundingClientRect().top + 56;
  let current = sections.value[0]?.round.index ?? 0;
  for (const sec of el.querySelectorAll<HTMLElement>("[data-round]")) {
    if (sec.getBoundingClientRect().top > line) break;
    current = Number(sec.dataset.round);
  }
  activeRound.value = current;
}

function onScroll() {
  if (frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    syncScrollState();
  });
}

async function scrollToBottom() {
  await nextTick();
  const el = bodyEl.value;
  if (!el) return;
  el.scrollTop = el.scrollHeight;
  syncScrollState();
}

/** 确保第 blockIndex 个块已渲染，再把选择器命中的元素滚入视野 */
async function reveal(blockIndex: number, selector: string, block: ScrollLogicalPosition) {
  if (blockIndex < 0) return;
  narrowView.value = "main";
  const need = filteredBlocks.value.length - blockIndex;
  if (need > renderCount.value) renderCount.value = need;
  await nextTick();
  bodyEl.value?.querySelector(selector)?.scrollIntoView({ block });
}

function jumpToRound(index: number) {
  void reveal(
    filteredBlocks.value.findIndex((b) => b.round === index),
    `[data-round="${index}"]`,
    "start",
  );
}

watch(
  bodyEl,
  (el, old) => {
    old?.removeEventListener("scroll", onScroll);
    if (!el) return;
    el.addEventListener("scroll", onScroll, { passive: true });
    void scrollToBottom();
  },
  { flush: "post" },
);

onBeforeUnmount(() => {
  bodyEl.value?.removeEventListener("scroll", onScroll);
  if (frame) cancelAnimationFrame(frame);
});

// 目录跟随正文高亮当前轮次
watch(activeRound, async (index) => {
  await nextTick();
  roundNav.value
    ?.querySelector(`[data-index-round="${index}"]`)
    ?.scrollIntoView({ block: "nearest" });
});

watch(filterKey, () => {
  renderCount.value = INITIAL_BLOCKS;
  void scrollToBottom();
});

// 新消息到达：扩展渲染范围，停在底部时跟随；历史被替换或回溯后回到底部
watch(
  () => gameStore.dialogHistory.length,
  (n, o) => {
    if (n > o) {
      renderCount.value += n - o;
      if (nearBottom) void scrollToBottom();
    } else {
      renderCount.value = INITIAL_BLOCKS;
      void scrollToBottom();
    }
  },
);

watch([() => uiStore.currentSettingsTab, () => uiStore.showSettings], () => {
  if (uiStore.currentSettingsTab === "history" && uiStore.showSettings) {
    renderCount.value = INITIAL_BLOCKS;
    void scrollToBottom();
  }
});

// --- 思考链 ---
const expandedThinking = ref(new Set<number>());

function toggleThinking(key: number) {
  const next = new Set(expandedThinking.value);
  if (!next.delete(key)) next.add(key);
  expandedThinking.value = next;
}

// --- 语音 ---
const playingLine = ref<number | null>(null);

async function playVoice(absIndex: number, audioFile: string) {
  const audio = audioRef.value;
  if (!audio) return;
  audio.src = await getVoiceAudio(audioFile);
  audio.volume = uiStore.characterVolume / 100;
  playingLine.value = absIndex;
  audio.play().catch(() => (playingLine.value = null));
}

function onLineClick(line: LineEntry) {
  if (!line.audioFile) return;
  // 拖选文字时不触发播放
  if (window.getSelection()?.toString()) return;
  if (playingLine.value === line.absIndex) {
    audioRef.value?.pause();
    playingLine.value = null;
    return;
  }
  void playVoice(line.absIndex, line.audioFile);
}

watch(
  () => uiStore.characterVolume,
  (v) => {
    if (audioRef.value) audioRef.value.volume = v / 100;
  },
);

const generatingVoice = ref(new Set<number>());

async function generateVoice(line: LineEntry) {
  const lineSeq = line.lineSeq;
  if (lineSeq === undefined || generatingVoice.value.has(lineSeq)) return;
  generatingVoice.value.add(lineSeq);
  try {
    const fileName = await invoke<string>("generate_line_voice", { lineSeq });
    // 写回对应台词并自动播放，重进历史页仍显示播放按钮
    const msg = gameStore.dialogHistory[line.absIndex];
    if (msg) msg.audioFile = fileName;
    await playVoice(line.absIndex, fileName);
  } catch (error: any) {
    console.error("生成语音失败:", error);
    await dialogStore.alert(
      t("settings.history.generateVoiceFailed", {
        error: typeof error === "string" ? error : error.message,
      }),
    );
  } finally {
    generatingVoice.value.delete(lineSeq);
  }
}

// --- 回溯 ---
async function handleBacktrack(messageSeq: number) {
  const confirmed = await dialogStore.confirm(
    t("settings.history.backtrackConfirm"),
    t("settings.history.backtrackConfirmTitle"),
  );
  if (!confirmed) return;

  try {
    const lines = await invoke<any[]>("rollback_conversation", { messageSeq });

    // 将后端返回值映射为 GameLineInit 形状后重建 dialogHistory
    gameStore.setGameMessages(convertInitLines(lines.map(toGameLineInit)));
    resetAfterRollback();
  } catch (error: any) {
    console.error("回溯对话失败:", error);
    await dialogStore.alert(
      t("settings.history.backtrackFailed", {
        error: typeof error === "string" ? error : error.message,
      }),
    );
  }
}

function toGameLineInit(line: any): GameLineInit {
  return {
    content: line.content,
    attribute: line.attribute,
    sender_role_id: line.sender_role_id,
    display_name: line.display_name,
    original_emotion: line.original_emotion,
    predicted_emotion: line.predicted_emotion,
    action_content: line.action_content,
    audio_file: line.audio_file,
    perceived_role_ids: line.perceived_role_ids,
    user_message_seq: line.user_message_seq,
    thinking: line.thinking ?? null,
    tts_content: line.tts_content ?? null,
  };
}

/** 回溯成功后清理前端残留：清掉未点击的事件队列、停止当前语音、复位界面状态。
 *  `rollback_conversation` 已等待 generation_lock，不会再有本回合迟到事件，清队列是安全的。 */
function resetAfterRollback() {
  eventQueue.clear();
  // clear() 会把队列置为暂停，主界面常驻时需要恢复消费
  eventQueue.resume();
  uiStore.showCharacterLine = "";
  uiStore.currentAvatarAudio = "None";
  gameStore.thinkingLength = 0;
}

// --- 编辑本轮台词 ---
const editState = ref<EditRoundState | null>(null);
const editSaving = ref(false);
const editError = ref("");
let editLineKey = 0;

/** 已标记删除的行仍留在列表里变灰，避免删除后其它行挪位错开后端的位置对应 */
const visibleEditLines = computed(() => editState.value?.lines ?? []);

const editDirty = computed(() => {
  const state = editState.value;
  if (!state) return false;
  if (state.player.trim() !== state.playerOriginal.trim()) return true;
  return state.lines.some(
    (line) =>
      line.deleted ||
      line.added ||
      line.content !== line.original ||
      line.emotion !== line.originalEmotion ||
      line.action !== line.originalAction,
  );
});

async function openEdit(messageSeq: number) {
  const history = gameStore.dialogHistory;
  const start = history.findIndex(
    (msg) =>
      msg.type === "message" &&
      msg.userMessageSeq === messageSeq &&
      !narrationNames.has(msg.displayName || ""),
  );
  if (start < 0) {
    await dialogStore.alert(t("settings.history.editNotFound"));
    return;
  }

  // 轮次内容到下一次玩家发言为止；旁白与系统提示不进入编辑列表
  const lines: EditCharacterLine[] = [];
  for (let i = start + 1; i < history.length; i++) {
    const msg = history[i];
    if (msg.type === "message") {
      if (!narrationNames.has(msg.displayName || "")) break;
      continue;
    }
    if (!msg.content || msg.senderRoleId == null || narrationNames.has(msg.displayName || ""))
      continue;
    lines.push({
      key: editLineKey++,
      name: msg.displayName || "",
      roleId: msg.senderRoleId ?? null,
      emotion: msg.emotion ?? "",
      content: msg.content,
      action: msg.motionText ?? "",
      original: msg.content,
      originalEmotion: msg.emotion ?? "",
      originalAction: msg.motionText ?? "",
      deleted: false,
      added: false,
    });
  }

  editError.value = "";
  editState.value = {
    seq: messageSeq,
    playerName:
      history[start].displayName ||
      gameStore.userName ||
      gameStore.mainRole?.roleName ||
      t("settings.history.you"),
    player: history[start].content,
    playerOriginal: history[start].content,
    lines,
  };
}

async function closeEdit() {
  if (editSaving.value) return;
  const state = editState.value;
  if (
    state &&
    editDirty.value &&
    !(await dialogStore.confirm(t("settings.history.editDiscardConfirm")))
  ) {
    return;
  }
  editState.value = null;
}

function addEditLine() {
  const state = editState.value;
  if (!state) return;
  const last = state.lines[state.lines.length - 1];
  state.lines.push({
    key: editLineKey++,
    name: last?.name || gameStore.mainRole?.roleName || "",
    roleId: last ? last.roleId : gameStore.mainRoleId >= 0 ? gameStore.mainRoleId : null,
    emotion: "",
    content: "",
    original: "",
    originalEmotion: "",
    originalAction: "",
    action: "",
    deleted: false,
    added: true,
  });
}

/** 删除只标记不从数组移除，再点一次恢复，避免删错后无处挽回 */
function toggleEditLineDeleted(line: EditCharacterLine) {
  line.deleted = !line.deleted;
}

async function saveEdit() {
  const state = editState.value;
  if (!state || editSaving.value) return;

  const player = state.player.trim();
  if (!player) {
    editError.value = t("settings.history.editPlayerRequired");
    return;
  }

  editSaving.value = true;
  editError.value = "";
  try {
    const lines = await invoke<any[]>("edit_round_lines", {
      messageSeq: state.seq,
      playerContent: player === state.playerOriginal ? null : player,
      assistantLines: state.lines.map((line) => ({
        sender_role_id: line.roleId,
        display_name: line.name || null,
        // 原有台词只是打开弹窗时取到的展示文本，未改动就不回传，避免剥掉原文里的大括号内容；
        // 新增台词没有原文，一律回传（留空时后端按删除处理）
        content: line.content === line.original && line.original ? null : line.content.trim(),
        emotion: line.emotion,
        action_content: line.action,
        deleted: line.deleted,
      })),
    });

    gameStore.setGameMessages(convertInitLines(lines.map(toGameLineInit)));
    // 编辑不改变对话进度：只清掉队列里可能重复上屏的旧回复，保留主界面当前展示
    eventQueue.clear();
    eventQueue.resume();
    editState.value = null;
  } catch (error: any) {
    console.error("编辑台词失败:", error);
    editError.value = t("settings.history.editFailed", {
      error: typeof error === "string" ? error : error.message,
    });
  } finally {
    editSaving.value = false;
  }
}
</script>

<style>
@keyframes history-eq {
  0%,
  100% {
    height: 30%;
  }
  50% {
    height: 100%;
  }
}
</style>
