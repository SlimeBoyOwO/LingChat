<template>
  <div class="space-y-3">
    <div class="flex flex-wrap items-center gap-2">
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
    <template v-else>
      <div ref="grid" class="flex items-start gap-3">
        <div
          v-for="(column, index) in columns"
          :key="index"
          class="flex min-w-0 flex-1 flex-col gap-3"
        >
          <button
            v-for="item in column"
            :key="item.id"
            class="group relative overflow-hidden rounded-xl border border-white/10 bg-gray-900/40 text-left shadow-lg shadow-black/30 transition-transform duration-200 hover:-translate-y-0.5"
            @click="open(item)"
          >
            <img
              :src="convertFileSrc(item.path)"
              class="block h-auto w-full"
              loading="lazy"
              @load="onLoad(item.id, $event)"
            />
            <span
              class="absolute top-2 left-2 rounded-full bg-gray-800/70 px-2.5 py-0.5 text-[0.65rem] font-medium text-white/90 backdrop-blur-sm"
            >
              {{ formatDate(item.created_at) }}
            </span>
            <span
              class="absolute inset-x-0 bottom-0 truncate bg-gradient-to-t from-black/70 to-transparent px-2.5 pt-6 pb-1.5 text-xs text-white/90 opacity-0 transition-opacity group-hover:opacity-100"
            >
              {{ titleOf(item) }}
            </span>
          </button>
        </div>
      </div>

      <div v-if="pageCount > 1" class="flex items-center justify-center gap-3 pt-1 text-sm">
        <button
          class="rounded-lg border border-white/15 p-1 text-white/70 transition-colors hover:bg-white/10 disabled:opacity-30"
          :disabled="page <= 1"
          @click="page--"
        >
          <ChevronLeft :size="16" />
        </button>
        <span class="text-white/60 tabular-nums">{{ page }} / {{ pageCount }}</span>
        <button
          class="rounded-lg border border-white/15 p-1 text-white/70 transition-colors hover:bg-white/10 disabled:opacity-30"
          :disabled="page >= pageCount"
          @click="page++"
        >
          <ChevronRight :size="16" />
        </button>
      </div>
    </template>

    <PhotoLightbox :src="active ? convertFileSrc(active.path) : ''" :detail="detail" @close="close">
      <template v-if="active">
        <input
          v-if="!detail"
          v-model="draftTitle"
          maxlength="64"
          class="w-56 rounded-lg border border-white/20 bg-black/40 px-3 py-1 text-white/90 outline-none placeholder:text-white/35 focus:border-white/40"
          :placeholder="titleOf(active)"
          @change="rename"
          @keydown.enter="($event.target as HTMLInputElement).blur()"
        />
        <button
          class="rounded-lg border border-white/20 px-3 py-1 text-white/70 hover:bg-white/10"
          @click="toggleDetail"
        >
          {{
            detail
              ? $t("settings.adventure.album.hideDetails")
              : $t("settings.adventure.album.details")
          }}
        </button>
        <button
          v-if="!detail"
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
      </template>

      <template #side>
        <div v-if="active" class="flex h-full flex-col text-white">
          <h2 class="truncate text-2xl font-semibold tracking-wide">{{ titleOf(active) }}</h2>
          <p class="mt-1.5 text-sm text-white/50">
            {{ formatTime(active.created_at) }}
            <span v-if="active.scene_name"> · {{ active.scene_name }}</span>
          </p>
          <p v-if="activeLines.length === 0" class="mt-8 text-sm text-white/40 italic">
            {{ $t("settings.adventure.album.noLines") }}
          </p>
          <!-- 台词像歌词一样滚动：越靠近中线越清晰，上下渐隐 -->
          <div
            v-else
            ref="lyrics"
            class="relative mt-4 min-h-0 flex-1 [scrollbar-width:none] overflow-y-auto [mask-image:linear-gradient(to_bottom,transparent,black_28%,black_72%,transparent)]"
            :style="{ paddingBlock: `${lyricsPad}px` }"
            @scroll="updateLyrics"
          >
            <p
              v-for="(line, index) in activeLines"
              :key="index"
              :ref="(el) => (lineEls[index] = el as HTMLElement)"
              class="origin-left py-2.5 transition-[opacity,transform] duration-300 ease-out"
              :style="lineStyles[index]"
            >
              <span v-if="line.speaker" class="mb-0.5 block text-xs text-white/50">
                {{ line.speaker }}
              </span>
              <span class="text-base leading-relaxed text-white/95">「{{ line.content }}」</span>
            </p>
          </div>
        </div>
      </template>
    </PhotoLightbox>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ChevronLeft, ChevronRight } from "@lucide/vue";
import {
  deleteAlbumPhoto,
  listAlbum,
  renameAlbumPhoto,
  type AlbumPhoto,
} from "@/api/services/image-generation";
import { useDirectorStore } from "@/stores/modules/director";
import PhotoLightbox from "@/components/director/PhotoLightbox.vue";

const PAGE_SIZE = 12;

const directorStore = useDirectorStore();
const photos = ref<AlbumPhoto[]>([]);
const loading = ref(true);
const filter = ref("");
const page = ref(1);
const active = ref<AlbumPhoto | null>(null);
const draftTitle = ref("");
const confirming = ref(false);
const detail = ref(false);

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

const pageCount = computed(() => Math.max(1, Math.ceil(filtered.value.length / PAGE_SIZE)));
const pageItems = computed(() =>
  filtered.value.slice((page.value - 1) * PAGE_SIZE, page.value * PAGE_SIZE),
);

watch(filter, () => (page.value = 1));
watch(pageCount, (count) => (page.value = Math.min(page.value, count)));

// 瀑布流：按容器宽度定列数，每张图放进当前最矮的一列；图片加载后按真实宽高比重排。
const grid = ref<HTMLElement>();
const columnCount = ref(3);
const ratios = reactive<Record<string, number>>({});

const columns = computed(() => {
  const cols: AlbumPhoto[][] = Array.from({ length: columnCount.value }, () => []);
  const heights = new Array(columnCount.value).fill(0);
  for (const item of pageItems.value) {
    const index = heights.indexOf(Math.min(...heights));
    cols[index].push(item);
    heights[index] += ratios[item.id] ?? 1.4;
  }
  return cols;
});

function onLoad(id: string, event: Event) {
  const img = event.target as HTMLImageElement;
  if (img.naturalWidth) ratios[id] = img.naturalHeight / img.naturalWidth;
}

const observer = new ResizeObserver(([entry]) => {
  const width = entry.contentRect.width;
  columnCount.value = width < 420 ? 2 : width < 760 ? 3 : 4;
});
watch(grid, (el, old) => {
  if (old) observer.unobserve(old);
  if (el) observer.observe(el);
});
onBeforeUnmount(() => observer.disconnect());

const formatDate = (value: string) => new Date(value).toLocaleDateString();
const formatTime = (value: string) => new Date(value).toLocaleString();

const titleOf = (item: AlbumPhoto) =>
  item.title || item.characters.map((c) => c.name).join("、") || item.scene_name || "—";

/** 旧照片的台词可能夹着 {} 包裹的系统提醒，展示时去掉。 */
const activeLines = computed(() =>
  (active.value?.lines ?? [])
    .map((line) => ({ ...line, content: line.content.replace(/\{[^{}]*\}/g, "").trim() }))
    .filter((line) => line.content),
);

// 详情台词：上下留出半屏空白，让首尾台词也能滚到中线。
const lyrics = ref<HTMLElement>();
const lineEls = ref<HTMLElement[]>([]);
const lyricsPad = ref(0);
const lineStyles = ref<Record<string, string>[]>([]);

function updateLyrics() {
  const box = lyrics.value;
  if (!box) return;
  const middle = box.scrollTop + box.clientHeight / 2;
  const half = box.clientHeight / 2 || 1;
  lineStyles.value = lineEls.value.filter(Boolean).map((el) => {
    const distance = Math.min(Math.abs(el.offsetTop + el.offsetHeight / 2 - middle) / half, 1);
    return {
      opacity: String(1 - distance * 0.8),
      transform: `scale(${1 - distance * 0.06})`,
    };
  });
}

/** 打开详情时从稍早的台词缓缓滚到最近一句。 */
async function playLyrics() {
  await nextTick();
  const box = lyrics.value;
  if (!box) return;
  lyricsPad.value = box.clientHeight * 0.45;
  await nextTick();
  box.scrollTop = Math.max(0, box.scrollHeight - box.clientHeight - box.clientHeight * 0.5);
  updateLyrics();
  box.scrollTo({ top: box.scrollHeight, behavior: "smooth" });
}

function toggleDetail() {
  lineEls.value = [];
  detail.value = !detail.value;
  if (detail.value) void playLyrics();
}

function open(item: AlbumPhoto) {
  active.value = item;
  draftTitle.value = item.title;
  confirming.value = false;
  detail.value = false;
}

function close() {
  active.value = null;
  detail.value = false;
}

async function rename() {
  const item = active.value;
  if (!item) return;
  const title = draftTitle.value.trim();
  if (title === item.title) return;
  try {
    await renameAlbumPhoto(item.id, title);
    item.title = title;
  } catch (error) {
    console.error("重命名照片失败:", error);
  }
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

async function load() {
  try {
    photos.value = await listAlbum();
  } catch (error) {
    console.error("读取相册失败:", error);
  } finally {
    loading.value = false;
  }
}

onMounted(load);
watch(() => directorStore.albumVersion, load);
</script>
