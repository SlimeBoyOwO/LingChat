<template>
  <Teleport to="body">
    <div
      v-if="item"
      class="fixed inset-0 z-9998 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      @click="$emit('close')"
    >
      <div
        class="flex max-h-[85vh] w-full max-w-lg flex-col overflow-hidden rounded-3xl border border-white/20 bg-slate-900/70 shadow-2xl"
        @click.stop
      >
        <div class="flex items-center justify-between border-b border-white/10 bg-white/10 p-4">
          <div class="min-w-0">
            <h3 class="text-lg font-bold text-white">
              {{
                kind === "music"
                  ? $t("settings.sound.meta.musicTitle")
                  : $t("settings.sound.meta.ambientTitle")
              }}
            </h3>
            <p class="truncate text-xs text-white/40">{{ item.name }}</p>
          </div>
          <button
            class="rounded-full p-2 text-white/50 transition-colors hover:bg-red-500/20 hover:text-white"
            @click="$emit('close')"
          >
            <X :size="18" />
          </button>
        </div>

        <div class="flex-1 space-y-4 overflow-y-auto p-4">
          <label class="flex flex-col gap-1.5 text-xs text-white/60">
            {{ $t("settings.sound.meta.alias") }}
            <input
              v-model="alias"
              :placeholder="item.name"
              class="rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder-white/30 focus:border-indigo-400 focus:outline-none"
            />
          </label>

          <div class="flex flex-col gap-1.5 text-xs text-white/60">
            <span>{{ $t("settings.sound.meta.volume") }}</span>
            <div class="flex items-center gap-3">
              <Slider v-model="volume" class="flex-1" />
              <span class="w-10 text-right text-white/70 tabular-nums">{{ volume }}%</span>
            </div>
            <span class="text-white/35">{{ $t("settings.sound.meta.volumeHint") }}</span>
          </div>

          <div class="flex flex-col gap-1.5 text-xs text-white/60">
            <div class="flex items-center justify-between">
              <span>{{ $t("settings.sound.meta.description") }}</span>
              <AiDescribeButton :loading="generating" @click="generate" />
            </div>
            <textarea
              v-model="description"
              rows="4"
              :placeholder="$t('settings.sound.meta.descriptionPlaceholder')"
              class="resize-none rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder-white/30 focus:border-indigo-400 focus:outline-none"
            ></textarea>
            <p v-if="error" role="alert" class="text-red-300">{{ error }}</p>
          </div>
        </div>

        <div class="flex justify-end gap-2 border-t border-white/10 bg-white/5 p-3">
          <Button
            class="border border-white/20 bg-transparent! text-sm! text-white/70! hover:bg-white/10!"
            @click="$emit('close')"
          >
            {{ $t("settings.sound.meta.cancel") }}
          </Button>
          <Button
            :disabled="saving"
            class="border-none bg-indigo-500! text-sm! text-white hover:bg-indigo-400! disabled:opacity-50"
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
import { ref, watch } from "vue";
import { X } from "@lucide/vue";
import { Button, Slider } from "../../base";
import AiDescribeButton from "@/components/ui/AiDescribeButton.vue";
import { describeAudioTrack, setAudioMeta } from "@/api/services/music";
import { unlockAchievement } from "@/api/services/achievement";

interface AudioItem {
  name: string;
  url: string;
  alias?: string;
  volume?: number;
  description?: string;
}

const props = defineProps<{ item: AudioItem | null; kind: "music" | "ambient" }>();
const emit = defineEmits<{ close: []; saved: [] }>();

const alias = ref("");
const volume = ref(100);
const description = ref("");
const generating = ref(false);
const saving = ref(false);
const error = ref("");

watch(
  () => props.item,
  (item) => {
    alias.value = item?.alias ?? "";
    volume.value = item?.volume ?? 100;
    description.value = item?.description ?? "";
    error.value = "";
  },
);

async function generate() {
  const item = props.item;
  if (!item || generating.value) return;
  generating.value = true;
  error.value = "";
  try {
    description.value = await describeAudioTrack(
      item.url,
      alias.value.trim() || item.name,
      props.kind,
    );
    if (props.kind === "music") {
      unlockAchievement("music_ai_description").catch(console.error);
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    generating.value = false;
  }
}

async function save() {
  const item = props.item;
  if (!item) return;
  saving.value = true;
  error.value = "";
  try {
    await setAudioMeta(item.url, {
      alias: alias.value,
      volume: Number(volume.value),
      description: description.value,
    });
    if (props.kind === "music") {
      if (description.value.trim()) unlockAchievement("music_description").catch(console.error);
      if (Number(volume.value) !== 100) unlockAchievement("music_volume").catch(console.error);
    }
    emit("saved");
    emit("close");
  } catch (e) {
    error.value = String(e);
  } finally {
    saving.value = false;
  }
}
</script>
