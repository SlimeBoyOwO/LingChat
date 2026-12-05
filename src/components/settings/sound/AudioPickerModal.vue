<template>
  <Teleport to="body">
    <div
      v-if="value"
      class="fixed inset-0 z-10000 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      @click="$emit('close')"
    >
      <div
        class="flex max-h-[85vh] w-full max-w-lg flex-col overflow-hidden rounded-3xl border border-white/20 bg-slate-900/70 shadow-2xl"
        @click.stop
      >
        <div class="flex items-center justify-between border-b border-white/10 bg-white/10 p-4">
          <h3 class="truncate text-lg font-bold text-white">{{ title }}</h3>
          <button
            class="rounded-full p-2 text-white/50 transition-colors hover:bg-red-500/20 hover:text-white"
            @click="$emit('close')"
          >
            <X :size="18" />
          </button>
        </div>

        <div class="flex-1 space-y-4 overflow-y-auto p-4">
          <section v-for="group in groups" :key="group.kind" class="space-y-1.5">
            <p class="text-xs text-white/60">{{ group.label }}</p>
            <div
              class="custom-scrollbar max-h-56 space-y-0.5 overflow-y-auto rounded-xl border border-white/10 bg-black/20 p-1.5"
            >
              <p v-if="!group.items.length" class="py-3 text-center text-xs text-white/35">
                {{ $t("settings.sound.smart.pickerEmpty") }}
              </p>
              <label
                v-for="item in group.items"
                :key="item.url"
                class="flex cursor-pointer items-center gap-2.5 rounded-lg border px-2.5 py-1.5 text-sm transition-colors"
                :class="
                  selected[group.kind].includes(item.url)
                    ? 'border-indigo-400/40 bg-indigo-500/20 text-white'
                    : 'border-transparent text-gray-300 hover:bg-white/10'
                "
              >
                <input
                  v-model="selected[group.kind]"
                  type="checkbox"
                  :value="item.url"
                  class="peer sr-only"
                />
                <span
                  class="flex h-4 w-4 shrink-0 items-center justify-center rounded-md border transition-colors peer-focus-visible:ring-2 peer-focus-visible:ring-indigo-400/60"
                  :class="
                    selected[group.kind].includes(item.url)
                      ? 'border-indigo-400 bg-indigo-500 text-white'
                      : 'border-white/30 bg-black/30'
                  "
                >
                  <Check
                    v-if="selected[group.kind].includes(item.url)"
                    :size="11"
                    :stroke-width="3"
                  />
                </span>
                <component
                  :is="group.kind === 'music' ? Music : Wind"
                  :size="13"
                  class="shrink-0"
                  :class="group.kind === 'music' ? 'text-purple-300/70' : 'text-teal-300/70'"
                />
                <span class="truncate">{{ item.alias || item.name }}</span>
                <span v-if="item.category" class="ml-auto shrink-0 text-xs text-white/30">{{
                  item.category
                }}</span>
              </label>
            </div>
          </section>
        </div>

        <div class="flex justify-end gap-2 border-t border-white/10 bg-white/5 p-3">
          <Button
            class="border border-white/20 bg-transparent! text-sm! text-white/70! hover:bg-white/10!"
            @click="$emit('close')"
          >
            {{ $t("settings.sound.meta.cancel") }}
          </Button>
          <Button
            class="border-none bg-indigo-500! text-sm! text-white hover:bg-indigo-400!"
            @click="save"
          >
            {{ $t("settings.sound.meta.save") }}
          </Button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Check, Music, Wind, X } from "@lucide/vue";
import { Button } from "../../base";
import { musicGetAll } from "@/api/services/music";
import { ambientGetAll } from "@/api/services/ambient";
import type { AudioBinding } from "@/composables/useSmartMusic";

interface AudioOption {
  name: string;
  url: string;
  alias?: string;
  category?: string;
}

/** 音频挑选弹窗：时段歌单只选音乐，场景/天气/粒子绑定可同时选音乐与环境音 */
const props = defineProps<{ value: AudioBinding | null; title: string; allowAmbient: boolean }>();
const emit = defineEmits<{ close: []; save: [value: AudioBinding] }>();
const { t } = useI18n();

const musics = ref<AudioOption[]>([]);
const ambients = ref<AudioOption[]>([]);
const selected = reactive<{ music: string[]; ambients: string[] }>({ music: [], ambients: [] });

const groups = computed(() => [
  { kind: "music" as const, label: t("settings.sound.smart.pickerMusic"), items: musics.value },
  ...(props.allowAmbient
    ? [
        {
          kind: "ambients" as const,
          label: t("settings.sound.smart.pickerAmbient"),
          items: ambients.value,
        },
      ]
    : []),
]);

const norm = (p: string) => p.replace(/\\/g, "/");
const baseName = (p: string) => norm(p).split("/").pop() ?? p;
const match = (refs: string[], items: AudioOption[]) =>
  items
    .filter((i) => refs.some((r) => norm(r) === norm(i.url) || baseName(r) === baseName(i.url)))
    .map((i) => i.url);

watch(
  () => props.value,
  async (value) => {
    if (!value) return;
    const [m, a] = await Promise.all([
      musicGetAll().catch(() => []),
      ambientGetAll().catch(() => []),
    ]);
    musics.value = m;
    ambients.value = a;
    selected.music = match(value.music, m);
    selected.ambients = match(value.ambients, a);
  },
);

function save() {
  emit("save", {
    music: [...selected.music],
    ambients: props.allowAmbient ? [...selected.ambients] : [],
  });
  emit("close");
}
</script>
