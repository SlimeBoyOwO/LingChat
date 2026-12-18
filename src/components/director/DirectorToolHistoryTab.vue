<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="shrink-0 border-b border-white/8 px-3 pt-1 pb-2.5">
      <div class="flex items-center gap-1.5 text-[0.68rem] text-white/55">
        <Settings2 :size="12" />
        <span>{{ $t("game.director.tools.settings") }}</span>
        <span v-if="store.savingSettings" class="ml-auto text-white/35">
          {{ $t("game.director.tools.saving") }}
        </span>
        <span v-else-if="store.settingsSaved" class="text-brand ml-auto">
          {{ $t("game.director.tools.saved") }}
        </span>
        <span
          v-else-if="store.settingsError"
          class="ml-auto max-w-[55%] truncate text-red-300"
          :title="store.settingsError"
        >
          {{ store.settingsError }}
        </span>
      </div>

      <div v-if="store.settings" class="mt-2 flex items-center gap-2">
        <div class="min-w-0 flex-1">
          <p class="text-[0.7rem] text-white/75">{{ $t("game.director.tools.maxRoundsTitle") }}</p>
          <p class="mt-0.5 text-[0.58rem] leading-snug text-white/35">
            {{ $t("game.director.tools.maxRoundsHint") }}
          </p>
          <p class="mt-0.5 text-[0.58rem] text-white/30">
            {{
              $t("game.director.tools.maxRoundsRange", {
                min: store.settings.min,
                max: store.settings.max,
                default: store.settings.default,
              })
            }}
          </p>
        </div>
        <div class="flex shrink-0 items-center gap-1.5">
          <input
            v-model.number="roundsInput"
            type="number"
            :min="store.settings.min"
            :max="store.settings.max"
            step="1"
            class="focus:border-brand/50 w-16 rounded-md border border-white/12 bg-black/25 px-2 py-1 text-center text-[0.72rem] text-white/85 outline-none"
            :aria-label="$t('game.director.tools.maxRoundsTitle')"
          />
          <button
            class="rounded-md border border-white/12 px-2 py-1 text-[0.66rem] text-white/70 transition-colors hover:bg-white/8 hover:text-white/90 disabled:cursor-not-allowed disabled:opacity-35"
            :disabled="!canSave"
            @click="saveSettings"
          >
            {{ $t("game.director.tools.save") }}
          </button>
        </div>
      </div>
      <p v-else-if="store.loadingSettings" class="mt-2 text-[0.64rem] text-white/30">
        {{ $t("game.director.context.loading") }}
      </p>
    </div>

    <div class="flex shrink-0 items-center gap-2 px-3 pt-2 pb-2 text-[0.66rem]">
      <span class="text-white/40">
        {{ $t("game.director.tools.count", { n: pairs.length }) }}
      </span>
      <button
        class="ml-auto inline-flex shrink-0 items-center gap-1 rounded-md border border-white/12 px-2 py-1 text-white/60 transition-colors hover:bg-white/8 hover:text-white/85 disabled:cursor-not-allowed disabled:opacity-40"
        :disabled="store.loadingTools || !store.available"
        @click="reload"
      >
        <RefreshCw :size="11" :class="{ 'animate-spin': store.loadingTools }" />
        {{ $t("game.director.context.refresh") }}
      </button>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-3 py-1">
      <p v-if="!store.available" class="px-2 py-8 text-center text-[0.78rem] text-white/35">
        {{ $t("game.director.unavailable.title") }}
      </p>
      <p
        v-else-if="store.loadingTools && pairs.length === 0"
        class="px-2 py-8 text-center text-[0.78rem] text-white/35"
      >
        {{ $t("game.director.context.loading") }}
      </p>
      <div v-else-if="pairs.length === 0" class="px-4 py-10 text-center">
        <Wrench :size="24" class="mx-auto mb-2 text-white/20" />
        <p class="text-[0.78rem] text-white/45">{{ $t("game.director.empty.tools") }}</p>
        <p class="mt-1 text-[0.68rem] leading-relaxed text-white/30">
          {{ $t("game.director.empty.toolsHint") }}
        </p>
      </div>

      <ul v-else class="space-y-2">
        <li
          v-for="(pair, index) in pairs"
          :key="`${pair.call.id}-${index}`"
          class="rounded-xl border border-white/10 bg-black/20 px-2.5 py-2"
        >
          <div class="flex items-center gap-1.5 text-[0.68rem]">
            <span class="text-sky-300/85">{{ pair.call.function.name }}</span>
            <span class="truncate font-mono text-[0.62rem] text-white/30">{{ pair.call.id }}</span>
            <span
              v-if="pair.result"
              class="ml-auto shrink-0 rounded-full border px-1.5 py-px text-[0.6rem]"
              :class="
                okOf(pair.result) ? 'border-brand/40 text-brand' : 'border-red-400/40 text-red-300'
              "
            >
              {{
                okOf(pair.result) ? $t("game.director.tools.ok") : $t("game.director.tools.failed")
              }}
            </span>
            <span v-else class="ml-auto shrink-0 text-[0.6rem] text-white/30">
              {{ $t("game.director.tools.noResult") }}
            </span>
          </div>

          <p class="mt-1.5 mb-0.5 text-[0.62rem] text-white/30">
            {{ $t("game.director.tools.args") }}
          </p>
          <pre
            class="max-h-40 overflow-y-auto rounded bg-black/30 p-1.5 font-mono text-[0.62rem] break-all whitespace-pre-wrap text-white/60"
            >{{ prettyJson(pair.call.function.arguments) }}</pre>

          <template v-if="pair.result">
            <p class="mt-1.5 mb-0.5 text-[0.62rem] text-white/30">
              {{ $t("game.director.tools.result") }}
            </p>
            <pre
              class="max-h-48 overflow-y-auto rounded bg-black/30 p-1.5 font-mono text-[0.62rem] break-all whitespace-pre-wrap text-white/60"
              >{{ pair.result.content }}</pre>
          </template>
        </li>
      </ul>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { RefreshCw, Settings2, Wrench } from "@lucide/vue";
import { useDirectorStore } from "@/stores/modules/director";
import type { DirectorMessage, DirectorToolCall } from "@/api/services/director";

const store = useDirectorStore();
const roundsInput = ref<number | null>(null);

const canSave = computed(() => {
  const settings = store.settings;
  const value = roundsInput.value;
  return (
    !!settings &&
    !store.savingSettings &&
    typeof value === "number" &&
    Number.isInteger(value) &&
    value >= settings.min &&
    value <= settings.max &&
    value !== settings.toolRounds
  );
});

watch(
  () => store.settings?.toolRounds,
  (value) => {
    if (value != null) roundsInput.value = value;
  },
  { immediate: true },
);

watch(roundsInput, () => {
  if (store.settingsSaved) store.settingsSaved = false;
});

function saveSettings() {
  if (!canSave.value || roundsInput.value == null) return;
  void store.saveToolRounds(roundsInput.value);
}

/** 工具调用与结果的配对：assistant.tool_calls + 紧随其后的 role=tool 消息 */
const pairs = computed(() => {
  const results = new Map<string, DirectorMessage>();
  for (const m of store.toolHistory) {
    if (m.role === "tool" && m.toolCallId) results.set(m.toolCallId, m);
  }
  const out: { call: DirectorToolCall; result: DirectorMessage | undefined }[] = [];
  for (const m of store.toolHistory) {
    if (m.role !== "assistant" || !m.toolCalls) continue;
    for (const call of m.toolCalls) out.push({ call, result: results.get(call.id) });
  }
  return out;
});

/** 工具结果由 ToolExecutor 统一编码成 {"ok":false,...}，不抛异常 */
function okOf(result: DirectorMessage): boolean {
  const raw = result.content ?? "";
  try {
    const parsed = JSON.parse(raw) as { ok?: boolean };
    return parsed.ok !== false;
  } catch {
    return true;
  }
}

const prettyJson = (raw: string) => {
  if (!raw) return "—";
  try {
    return JSON.stringify(JSON.parse(raw), null, 2);
  } catch {
    return raw;
  }
};

function reload() {
  void store.loadToolHistory();
}

onMounted(() => {
  void store.loadSettings();
  if (store.ready && store.available) reload();
});
watch(
  () => store.ready,
  (ready) => {
    if (ready && store.available) reload();
  },
);
</script>
