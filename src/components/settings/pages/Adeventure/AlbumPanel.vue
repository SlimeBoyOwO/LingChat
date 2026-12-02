<template>
  <div class="space-y-3">
    <div class="flex items-center gap-2">
      <select
        v-model="filter"
        class="rounded-lg border border-white/10 bg-gray-900/60 px-2 py-1 text-sm text-white/85 outline-none"
      >
        <option value="">{{ $t("settings.adventure.album.all") }}</option>
        <option v-for="c in characters" :key="c.folder" :value="c.folder">{{ c.name }}</option>
      </select>
      <span class="text-xs text-gray-400">
        {{ $t("settings.adventure.album.count", { n: filtered.length }) }}
      </span>
    </div>

    <p v-if="loading" class="py-8 text-center text-gray-400">{{ $t("settings.shared.loading") }}</p>
    <div v-else-if="filtered.length === 0" class="py-10 text-center text-gray-400">
      <p class="mb-1">{{ $t("settings.adventure.album.empty") }}</p>
      <p class="text-sm text-gray-500">{{ $t("settings.adventure.album.emptyDesc") }}</p>
    </div>
    <div v-else class="grid grid-cols-2 gap-3 md:grid-cols-3">
      <button
        v-for="item in filtered"
        :key="item.id"
        class="group hover:border-brand/50 overflow-hidden rounded-xl border border-gray-700 bg-gray-800/50 text-left transition-colors"
        @click="open(item)"
      >
        <img :src="convertFileSrc(item.path)" class="aspect-video w-full object-cover" />
        <div class="px-2 py-1.5">
          <p class="truncate text-xs text-white/80">
            {{ item.characters.map((c) => c.name).join("、") || item.scene_name || "—" }}
          </p>
          <p class="text-[0.65rem] text-gray-500">{{ formatDate(item.created_at) }}</p>
        </div>
      </button>
    </div>

    <Teleport to="body">
      <div
        v-if="active"
        class="fixed inset-0 z-[2000] flex flex-col items-center justify-center gap-3 bg-black/85 p-4"
        @click.self="close"
      >
        <img :src="convertFileSrc(active.path)" class="max-h-[80vh] max-w-full rounded-lg" />
        <div class="flex items-center gap-3 text-sm">
          <span class="text-white/60">{{ active.scene_name }}</span>
          <button
            class="rounded-lg border px-3 py-1 transition-colors"
            :class="
              confirming
                ? 'border-red-400/60 text-red-300'
                : 'border-white/20 text-white/70 hover:bg-white/10'
            "
            @click="remove"
          >
            {{
              confirming
                ? $t("settings.adventure.album.confirmDelete")
                : $t("settings.adventure.album.delete")
            }}
          </button>
          <button
            class="rounded-lg border border-white/20 px-3 py-1 text-white/70 hover:bg-white/10"
            @click="close"
          >
            {{ $t("settings.adventure.album.close") }}
          </button>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { deleteAlbumPhoto, listAlbum, type AlbumPhoto } from "@/api/services/image-generation";

const photos = ref<AlbumPhoto[]>([]);
const loading = ref(true);
const filter = ref("");
const active = ref<AlbumPhoto | null>(null);
const confirming = ref(false);

const characters = computed(() => {
  const map = new Map<string, string>();
  for (const p of photos.value) for (const c of p.characters) map.set(c.folder, c.name);
  return [...map].map(([folder, name]) => ({ folder, name }));
});

const filtered = computed(() =>
  filter.value
    ? photos.value.filter((p) => p.characters.some((c) => c.folder === filter.value))
    : photos.value,
);

const formatDate = (value: string) => new Date(value).toLocaleString();

function open(item: AlbumPhoto) {
  active.value = item;
  confirming.value = false;
}

function close() {
  active.value = null;
}

async function remove() {
  if (!active.value) return;
  if (!confirming.value) {
    confirming.value = true;
    return;
  }
  const id = active.value.id;
  try {
    await deleteAlbumPhoto(id);
    photos.value = photos.value.filter((p) => p.id !== id);
    close();
  } catch (error) {
    console.error("删除照片失败:", error);
  }
}

onMounted(async () => {
  try {
    photos.value = await listAlbum();
  } catch (error) {
    console.error("读取相册失败:", error);
  } finally {
    loading.value = false;
  }
});
</script>
