<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="flex shrink-0 items-center gap-2 px-3 pt-1 pb-2 text-[0.66rem]">
      <span class="text-white/40">
        {{ $t("game.director.tools.count", { n: pairs.length }) }}
      </span>
      <button
        class="ml-auto inline-flex shrink-0 items-center gap-1 rounded-md border border-white/12 px-2 py-1 text-white/60 transition-colors hover:bg-white/8 hover:text-white/85 disabled:cursor-not-allowed disabled:opacity-40"
        :disabled="refreshing || !store.available"
        @click="reload"
      >
        <RefreshCw :size="11" :class="{ 'animate-spin': refreshing }" />
        {{ $t("game.director.context.refresh") }}
      </button>
    </div>

    <!-- 本轮进行中：流式过程里逐条追加，不落库也能看见 -->
    <section
      v-if="store.activeCalls.length > 0"
      class="max-h-1/2 shrink-0 overflow-y-auto px-3 pb-2"
    >
      <p class="mb-1 text-[0.64rem] text-white/35">{{ $t("game.director.tools.currentRound") }}</p>
      <ul class="space-y-1">
        <li
          v-for="call in store.activeCalls"
          :key="call.callId"
          class="rounded-lg border border-white/10 bg-white/5 px-2 py-1.5 text-[0.68rem]"
        >
          <div class="flex items-center gap-1.5">
            <span class="text-sky-300/85">{{ call.tool }}</span>
            <span
              class="ml-auto shrink-0 rounded-full border px-1.5 py-px text-[0.6rem]"
              :class="
                call.ok === null
                  ? 'border-white/15 text-white/40'
                  : call.ok
                    ? 'border-brand/40 text-brand'
                    : 'border-red-400/40 text-red-300'
              "
            >
              {{
                call.ok === null
                  ? $t("game.director.tools.running")
                  : call.ok
                    ? $t("game.director.tools.ok")
                    : $t("game.director.tools.failed")
              }}
            </span>
          </div>
          <pre
            class="mt-1 max-h-24 overflow-y-auto font-mono text-[0.6rem] break-all whitespace-pre-wrap text-white/45"
            >{{ prettyJson(JSON.stringify(call.args)) }}</pre>
          <pre
            v-if="call.output"
            class="mt-0.5 max-h-28 overflow-y-auto font-mono text-[0.6rem] break-all whitespace-pre-wrap text-white/50"
            >{{ call.output }}</pre>
        </li>
      </ul>
    </section>

    <div class="min-h-0 flex-1 overflow-y-auto px-3 py-1">
      <p v-if="!store.available" class="px-2 py-8 text-center text-[0.78rem] text-white/35">
        {{ $t("game.director.unavailable.title") }}
      </p>
      <p
        v-else-if="refreshing && pairs.length === 0"
        class="px-2 py-8 text-center text-[0.78rem] text-white/35"
      >
        {{ $t("game.director.context.loading") }}
      </p>
      <div
        v-else-if="pairs.length === 0 && store.activeCalls.length === 0"
        class="px-4 py-10 text-center"
      >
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
import { computed, ref } from "vue";
import { RefreshCw, Wrench } from "@lucide/vue";
import { useDirectorStore } from "@/stores/modules/director";
import type { DirectorMessage, DirectorToolCall } from "@/api/services/director";

const store = useDirectorStore();

/** 工具调用与结果的配对：assistant.tool_calls + 紧随其后的 role=tool 消息 */
const pairs = computed(() => {
  const out: { call: DirectorToolCall; result?: DirectorMessage }[] = [];
  const pending = new Map<string, (typeof out)[number]>();
  for (const message of store.messages) {
    if (message.role === "tool" && message.toolCallId) {
      const pair = pending.get(message.toolCallId);
      if (pair) pair.result = message;
      continue;
    }
    pending.clear();
    for (const call of message.toolCalls ?? []) {
      const pair = { call };
      pending.set(call.id, pair);
      out.push(pair);
    }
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

const refreshing = ref(false);
async function reload() {
  refreshing.value = true;
  try {
    await store.loadState();
  } finally {
    refreshing.value = false;
  }
}
</script>
