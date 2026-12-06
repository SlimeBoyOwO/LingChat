<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="flex shrink-0 items-center gap-2 px-3 pt-1 pb-2 text-[0.66rem]">
      <span class="text-white/40">
        {{ $t("game.director.tools.count", { n: calls.length }) }}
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
        v-else-if="store.loadingTools && calls.length === 0"
        class="px-2 py-8 text-center text-[0.78rem] text-white/35"
      >
        {{ $t("game.director.context.loading") }}
      </p>
      <div
        v-else-if="calls.length === 0 && store.activeCalls.length === 0"
        class="px-4 py-10 text-center"
      >
        <Wrench :size="24" class="mx-auto mb-2 text-white/20" />
        <p class="text-[0.78rem] text-white/45">{{ $t("game.director.empty.tools") }}</p>
        <p class="mt-1 text-[0.68rem] leading-relaxed text-white/30">
          {{ $t("game.director.empty.toolsHint") }}
        </p>
      </div>

      <div v-else class="space-y-2">
        <AgentToolCard v-for="call in calls" :key="call.callId" :run="call" />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, watch } from "vue";
import { RefreshCw, Wrench } from "@lucide/vue";
import { useDirectorStore } from "@/stores/modules/director";
import AgentToolCard from "@/components/script-editor/agent/AgentToolCard.vue";

const store = useDirectorStore();

const calls = computed(() => [
  ...new Map(
    [...store.toolHistory, ...store.activeCalls].map((call) => [call.callId, call]),
  ).values(),
]);

function reload() {
  void store.loadToolHistory();
}

onMounted(() => {
  if (store.ready && store.available) reload();
});
watch(
  () => store.ready,
  (ready) => {
    if (ready && store.available) reload();
  },
);
</script>
