<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 py-3">
      <!-- 开关与间隔 -->
      <section class="rounded-xl border border-white/10 bg-white/4 px-3 py-2.5">
        <label class="flex items-center gap-2">
          <input
            type="checkbox"
            class="h-3.5 w-3.5 accent-sky-400"
            :checked="store.draftEnabled"
            @change="toggle($event)"
          />
          <span class="text-[0.78rem] text-white/80">{{ $t("game.director.draft.enable") }}</span>
        </label>
        <div class="mt-2 flex items-center gap-2 text-[0.7rem] text-white/45">
          <span>{{ $t("game.director.draft.interval") }}</span>
          <input
            type="number"
            min="1"
            max="20"
            class="w-14 rounded-md border border-white/12 bg-black/30 px-1.5 py-0.5 text-center text-[0.72rem] text-white/85 outline-none focus:border-sky-400/50"
            :value="store.draftInterval"
            @change="setInterval($event)"
          />
          <span>{{ $t("game.director.draft.rounds") }}</span>
        </div>
      </section>

      <!-- 状态行 -->
      <p class="text-[0.68rem] text-white/40">{{ stateLabel }}</p>
      <p
        v-if="store.draft.error"
        class="rounded-lg border border-red-400/35 bg-red-500/10 px-2.5 py-1.5 text-[0.72rem] text-red-200"
      >
        {{ store.draft.error }}
      </p>

      <!-- 草案内容 -->
      <section v-if="draft" class="rounded-xl border border-white/10 bg-white/4 px-3 py-2.5">
        <div class="flex items-center gap-2">
          <span class="truncate text-[0.8rem] font-medium text-white/85">{{ draft.title }}</span>
          <span class="ml-auto shrink-0 text-[0.64rem] text-white/35">
            {{ $t("game.director.draft.count", { n: draft.events.length }) }}
          </span>
        </div>
        <p v-if="draft.summary" class="mt-1 text-[0.72rem] leading-relaxed text-white/50">
          {{ draft.summary }}
        </p>

        <ol class="mt-2 space-y-1">
          <li
            v-for="(event, i) in draft.events"
            :key="i"
            class="flex gap-2 rounded-lg bg-black/20 px-2 py-1 text-[0.7rem] leading-relaxed"
          >
            <span class="shrink-0 text-white/30">{{ i + 1 }}.</span>
            <span class="shrink-0 text-sky-200/80">{{ labelOf(event.eventType) }}</span>
            <span class="min-w-0 flex-1 truncate text-white/45">{{ summarize(event) }}</span>
          </li>
        </ol>

        <div class="mt-2.5 flex items-center gap-2">
          <button
            class="rounded-lg border border-emerald-400/40 bg-emerald-400/12 px-3 py-1.5 text-[0.74rem] text-emerald-200 transition-colors hover:bg-emerald-400/24 disabled:opacity-40"
            :disabled="!store.canConfirm || store.loadingDraft"
            @click="store.confirmDraft()"
          >
            {{ $t("game.director.draft.confirm") }}
          </button>
          <button
            class="rounded-lg border border-white/12 px-3 py-1.5 text-[0.74rem] text-white/55 transition-colors hover:bg-white/8 disabled:opacity-40"
            :disabled="store.loadingDraft"
            @click="store.discardDraft()"
          >
            {{ $t("game.director.draft.discard") }}
          </button>
        </div>
      </section>

      <p v-else-if="store.draft.state === 'idle'" class="px-2 py-6 text-center text-[0.76rem] text-white/30">
        {{ $t("game.director.draft.empty") }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useDirectorStore } from "@/stores/modules/director";
import type { DirectorDraftEvent } from "@/api/services/director";

const { t } = useI18n();
const store = useDirectorStore();

const draft = computed(() => store.draft.draft);

const stateLabel = computed(() => {
  const key = `game.director.draft.state.${store.draft.state}`;
  return t(key);
});

/** 事件类型的中文名：优先查文案表，查不到就显示原键名 */
function labelOf(type: string) {
  const key = `game.director.draft.event.${type}`;
  const label = t(key);
  return label === key ? type : label;
}

/** 一条事件的可读摘要：取第一个有值的参数。 */
function summarize(event: DirectorDraftEvent) {
  const args = event.arguments ?? {};
  for (const key of ["text", "imagePath", "musicPath", "soundPath", "ambientPath", "effect"]) {
    const value = args[key];
    if (typeof value === "string" && value.trim()) return `${key}: ${value}`;
  }
  return JSON.stringify(args).slice(0, 80);
}

function toggle(event: Event) {
  const checked = (event.target as HTMLInputElement).checked;
  void store.setDraftEnabled(checked);
}

function setInterval(event: Event) {
  const value = Number((event.target as HTMLInputElement).value);
  void store.setDraftInterval(Number.isFinite(value) ? value : store.draftInterval);
}

onMounted(() => {
  void store.loadDraft();
});
</script>
