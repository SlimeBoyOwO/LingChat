<template>
  <Teleport to="body">
    <dialog
      ref="panel"
      class="app-dialog fixed inset-0 m-auto max-h-[calc(100%-2rem)] w-[calc(100%-2rem)] max-w-md overflow-y-auto rounded-xl border border-white/20 bg-slate-900 p-0 text-white backdrop:bg-black/45 backdrop:backdrop-blur-[5px]"
      :aria-labelledby="titleId"
      :aria-describedby="messageId"
      @cancel.stop.prevent="dismiss"
      @keydown.enter.self.prevent="dialogStore.ok()"
      @keydown.stop
      @keyup.stop
    >
      <div class="relative p-8">
        <div
          class="text-brand absolute top-4 right-4 flex h-10 w-10 -rotate-18 transform items-center justify-center rounded-full shadow-md"
        >
          <PawPrint :size="30" />
        </div>
        <div class="bg-brand absolute top-0 right-0 left-0 h-1"></div>
        <div class="mb-4 flex items-center gap-3">
          <TriangleAlert v-if="dialogStore.type === 'alert'" class="text-brand h-6 w-6 shrink-0" />
          <Info v-else class="text-brand h-6 w-6 shrink-0" />
          <h3 :id="titleId" class="text-xl font-bold text-white">{{ dialogStore.title }}</h3>
        </div>
        <p :id="messageId" class="text-base leading-relaxed whitespace-pre-wrap text-white/80">
          {{ dialogStore.message }}
        </p>
        <div class="mt-6 flex justify-end gap-2.5 border-t border-slate-800/80 pt-4">
          <button
            v-if="dialogStore.type === 'confirm'"
            @click="dialogStore.cancel()"
            type="button"
            class="rounded-xl border border-white/20 bg-transparent px-6 py-1.5 text-sm font-bold text-white/70 transition-all hover:bg-white/10 hover:text-white"
          >
            {{ $t("ui.appDialog.cancel") }}
          </button>
          <button
            @click="dialogStore.ok()"
            type="button"
            autofocus
            class="rounded-xl bg-cyan-500 px-6 py-1.5 text-sm font-bold text-white shadow-lg shadow-cyan-500/25 transition-all hover:bg-cyan-400 active:scale-100"
          >
            {{ $t("ui.appDialog.ok") }}
          </button>
        </div>
      </div>
    </dialog>
  </Teleport>
</template>

<script setup lang="ts">
import { ref, useId, watch } from "vue";
import { Info, TriangleAlert, PawPrint } from "@lucide/vue";
import { useDialogStore } from "@/stores/modules/ui/dialog";

const dialogStore = useDialogStore();
const panel = ref<HTMLDialogElement>();
const titleId = useId();
const messageId = useId();

watch(
  [panel, () => dialogStore.isOpen],
  ([el, open]) => {
    if (!el || el.open === open) return;
    if (open) el.showModal();
    else el.close();
  },
  { flush: "post", immediate: true },
);

function dismiss() {
  if (dialogStore.type === "confirm") dialogStore.cancel();
  else dialogStore.ok();
}
</script>
