<template>
  <!-- 全局唯一背景音乐层：由 App.vue 在主窗口常驻挂载一次，
       <audio> 不随路由卸载，故 /chat 与 /pet 之间切换时音乐不中断、不从头重播。
       保留真实 DOM <audio>（AudioAcrossFade 内含两条、带 crossorigin），
       以继续兼容 audioOutputManager 的 DOM 扫描与频谱采集。 -->
  <AudioAcrossFade
    ref="player"
    :src="backgroundMusicSrc"
    :volume="bgmVolume"
    :paused="bgmPaused"
    :stopped="uiStore.bgMusicStoped"
    :rate="uiStore.bgMusicPlaybackRate"
    :fade-in="fadeInMs"
    :fade-out="fadeOutMs"
    :loop="bgmLoop"
    @ended="handleTrackEnd"
  />

  <!-- 切歌提示：右下角贴底右对齐滑入一行曲名，短暂停留后滑回 -->
  <Transition name="bgm-toast">
    <div
      v-if="toastVisible"
      class="pointer-events-none fixed right-[calc(12px+var(--safe-area-inset-right))] bottom-[calc(8px+var(--safe-area-inset-bottom))] z-1000 max-w-[60vw] truncate text-xs tracking-wide text-white/90 [text-shadow:0_1px_3px_rgba(0,0,0,0.8)]"
    >
      {{ $t("game.bgmToast.text", { name: toastName }) }}
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useUIStore } from "@/stores/modules/ui/ui";
import { musicGetAll, refreshAudioVolumeScale, volumeScaleOf } from "@/api/services/music";
import { toPlayableMediaUrl } from "@/utils/mediaUrl";
import AudioAcrossFade from "./AudioAcrossFade.vue";
import { autoLoopSingle, nextAutoTrack, startSmartMusic } from "@/composables/useSmartMusic";
import type { MusicTrack } from "@/types";

const uiStore = useUIStore();
const route = useRoute();

onMounted(() => {
  void refreshAudioVolumeScale();
  startSmartMusic();
});

// 允许出声：聊天 / 桌宠路由，或当前有游戏渲染层在场 ——
// 后者覆盖剧本编辑器试玩覆盖层，也能自动适配未来复用 GameBackground 的场景。
// 主菜单、工坊、非试玩的编辑器一律静音。
const routeAllowsBgm = computed(
  () => route.path === "/chat" || route.path === "/pet" || uiStore.gameLayerCount > 0,
);

// 手动暂停 或 当前路由不该出声 或 轻量模式 → 暂停。
// 只暂停不重置，<audio> 与 currentTime 都保留，回到允许场景时接着原进度播
const bgmPaused = computed(
  () => uiStore.bgMusicPaused || uiStore.liteMode || !routeAllowsBgm.value,
);

// 剧本 music 事件对 BGM 的覆盖，与玩家全局设置协作（同 ambient 单轨语义）：
// volume 与玩家背景音音量相乘，loop/fade 为 null 时沿用玩家全局偏好。
const bgmVolume = computed(
  () =>
    uiStore.backgroundVolume *
    (uiStore.bgMusicScriptVolume / 100) *
    volumeScaleOf(uiStore.currentBackgroundMusic),
);

// fade=false 时传 0，AudioAcrossFade 内钳制到一个步长间隔，等效于立即切换
const fadeInMs = computed(() =>
  uiStore.bgMusicOverrideFade ? (uiStore.bgMusicOverrideFadeIn ?? 800) : 0,
);
const fadeOutMs = computed(() =>
  uiStore.bgMusicOverrideFade ? (uiStore.bgMusicOverrideFadeOut ?? 800) : 0,
);

// 剧本显式覆盖循环时优先；否则沿用玩家播放模式（单曲循环或智能单曲）
const bgmLoop = computed(
  () =>
    uiStore.bgMusicOverrideLoop ?? (uiStore.bgMusicMode === "loop-single" || autoLoopSingle.value),
);

// 原始路径 → 可播放 URL（Android 走 blob），由本层统一做转换。
// immediate：本层在启动时即挂载，currentBackgroundMusic 可能已被存档恢复
const backgroundMusicSrc = ref("None");
let bgmLoadSeq = 0;
watch(
  () => uiStore.currentBackgroundMusic,
  async (src) => {
    const seq = ++bgmLoadSeq;
    if (!src || src === "None") {
      backgroundMusicSrc.value = "None";
      return;
    }
    try {
      const url = await toPlayableMediaUrl(src);
      // 竞态守卫：期间已切换过歌曲则丢弃过期结果
      if (seq !== bgmLoadSeq) return;
      backgroundMusicSrc.value = url;
    } catch (e) {
      if (seq !== bgmLoadSeq) return;
      console.warn("背景音乐加载失败:", src, e);
      backgroundMusicSrc.value = "None";
    }
  },
  { immediate: true },
);

// ─── 切歌提示 ───────────────────────────────────────────
const toastVisible = ref(false);
const toastName = ref("");
let toastTimer: ReturnType<typeof setTimeout> | null = null;
let toastSeq = 0;

// 曲名优先取音乐库的别名/文件名，查不到时退回原始文件名
async function resolveTrackName(url: string): Promise<string> {
  try {
    const list = await musicGetAll();
    const matched = list.find((item) => item.url === url);
    if (matched?.alias || matched?.name) return matched.alias || matched.name;
  } catch (e) {
    console.warn("切歌提示：读取音乐列表失败:", e);
  }
  const fileName = decodeURIComponent(url.split("/").pop() || "");
  return fileName.replace(/\.[^/.]+$/, "") || fileName;
}

watch(
  () => uiStore.currentBackgroundMusic,
  async (src) => {
    const seq = ++toastSeq;
    if (!src || src === "None") {
      toastVisible.value = false;
      return;
    }
    const name = await resolveTrackName(src);
    // 期间又切了歌，这条提示已过期
    if (seq !== toastSeq) return;
    toastName.value = name;
    toastVisible.value = true;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastVisible.value = false;
    }, 2800);
  },
);

onUnmounted(() => {
  if (toastTimer) clearTimeout(toastTimer);
});

// 当前曲目自然播完（单曲循环由 AudioAcrossFade 内部处理，不会走到这里）→ 按播放模式接下一首。
// 原先这段逻辑在声音设置页里，只有设置页打开时才生效
const player = ref<InstanceType<typeof AudioAcrossFade> | null>(null);

/** 下一首恰好就是当前曲目时 src 不变、不会重新加载，必须显式重播，否则停在结尾。 */
function playOrReplay(url: string) {
  if (url === uiStore.currentBackgroundMusic) {
    uiStore.bgMusicPaused = false;
    uiStore.bgMusicStoped = false;
    player.value?.replay();
    return;
  }
  uiStore.currentBackgroundMusic = url;
  uiStore.bgMusicPaused = false;
  uiStore.bgMusicStoped = false;
}

const handleTrackEnd = async () => {
  // 剧本显式关闭循环时播完即止，不被玩家的全局轮换接管（对齐 ambient 的 loop:false）
  if (uiStore.bgMusicOverrideLoop === false) return;
  if (uiStore.bgMusicMode === "loop-single") return;

  // 智能音乐的时段或场景歌单在自己的列表里轮换
  const auto = nextAutoTrack();
  if (auto) {
    playOrReplay(auto);
    return;
  }

  let list: MusicTrack[];
  try {
    list = await musicGetAll();
  } catch (e) {
    console.warn("加载音乐列表失败:", e);
    return;
  }
  if (list.length === 0) return;

  const current = uiStore.currentBackgroundMusic;
  let next: MusicTrack | undefined;
  if (uiStore.bgMusicMode === "random") {
    // 排除当前曲目；只剩它一首时原地重播
    const candidates = list.filter((m) => m.url !== current);
    const pool = candidates.length ? candidates : list;
    next = pool[Math.floor(Math.random() * pool.length)];
  } else {
    const currentIndex = list.findIndex((m) => m.url === current);
    next = list[currentIndex === -1 ? 0 : (currentIndex + 1) % list.length];
  }
  if (!next) return;
  playOrReplay(next.url);
};
</script>

<style scoped>
.bgm-toast-enter-active,
.bgm-toast-leave-active {
  transition:
    transform 0.35s cubic-bezier(0.22, 1, 0.36, 1),
    opacity 0.35s ease;
}

.bgm-toast-enter-from,
.bgm-toast-leave-to {
  transform: translateX(calc(100% + 40px));
  opacity: 0;
}
</style>
