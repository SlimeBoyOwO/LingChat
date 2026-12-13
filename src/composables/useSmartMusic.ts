/**
 * 智能音乐：时段默认音乐、Agent 氛围选曲、场景/天气/粒子绑定的音乐与环境音。
 *
 * 只在事件发生时（切场景、切天气粒子、进入新时段、改配置）动手，玩家手动换的歌不会被拉回。
 * 自动来源之间按 Agent > 场景 > 时段 的优先级，低优先级的触发不覆盖高优先级正在播的选择。
 * 剧本进行中整体暂停。配置存后端 settings.json（music.smart），由主窗口的 BgmLayer 启动控制器。
 */
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useUIStore } from "@/stores/modules/ui/ui";
import { useGameStore } from "@/stores/modules/game";
import { useSettingsStore } from "@/stores/modules/settings";
import { musicGetAll } from "@/api/services/music";
import { ambientGetAll } from "@/api/services/ambient";

/** 一组绑定：音乐歌单与环境音，条目为音频路径（或仅文件名） */
export interface AudioBinding {
  music: string[];
  ambients: string[];
}

export interface TimeSlot {
  /** HH:MM，结束早于开始表示跨午夜 */
  start: string;
  end: string;
  music: string[];
}

export interface SmartMusicConfig {
  enabled: boolean;
  timeSlots: { enabled: boolean; slots: TimeSlot[] };
  /** 氛围选曲：每隔 interval 轮对话参考最近 window 条台词；带描述的曲目超过 ragThreshold 首时先检索 */
  agent: { enabled: boolean; interval: number; window: number; ragThreshold: number };
  /** 键为 scene:<场景id> / weather:<特效key> / particle:<特效key> */
  ambience: { enabled: boolean; bindings: Record<string, AudioBinding> };
}

const defaultConfig = (): SmartMusicConfig => ({
  enabled: true,
  timeSlots: { enabled: false, slots: [] },
  agent: { enabled: false, interval: 15, window: 25, ragThreshold: 10 },
  ambience: {
    enabled: true,
    bindings: { "particle:Fireflies": { music: [], ambients: ["夜晚音效.mp3"] } },
  },
});

export const smartMusicConfig = ref<SmartMusicConfig>(defaultConfig());
let configLoaded: Promise<void> | null = null;

export function loadSmartMusicConfig(): Promise<void> {
  configLoaded ??= invoke<Partial<SmartMusicConfig> | null>("get_smart_music_config")
    .then((saved) => {
      if (saved) {
        const base = defaultConfig();
        smartMusicConfig.value = {
          enabled: saved.enabled ?? base.enabled,
          timeSlots: { ...base.timeSlots, ...saved.timeSlots },
          agent: { ...base.agent, ...saved.agent },
          ambience: { ...base.ambience, ...saved.ambience },
        };
      }
      watch(
        smartMusicConfig,
        (config) => {
          invoke("set_smart_music_config", { config }).catch((e) =>
            console.warn("保存智能音乐配置失败:", e),
          );
        },
        { deep: true },
      );
    })
    .catch((e) => console.warn("读取智能音乐配置失败:", e));
  return configLoaded;
}

export const bindingKey = (kind: "scene" | "weather" | "particle", id: string) => `${kind}:${id}`;

const norm = (p: string) => p.replace(/\\/g, "/");
const baseName = (p: string) => norm(p).split("/").pop() ?? p;

/** 保存一组绑定，音乐与环境音都为空时删除 */
export function setBinding(key: string, binding: AudioBinding) {
  const bindings = smartMusicConfig.value.ambience.bindings;
  if (binding.music.length || binding.ambients.length) bindings[key] = binding;
  else delete bindings[key];
}

/** 路径 / 文件名 → 显示名（别名优先），供绑定摘要显示 */
const audioNames = ref(new Map<string, string>());

export async function refreshAudioNames(): Promise<void> {
  const [musics, ambients] = await Promise.all([
    musicGetAll().catch(() => []),
    ambientGetAll().catch(() => []),
  ]);
  const map = new Map<string, string>();
  for (const item of [...musics, ...ambients]) {
    const label = item.alias || item.name;
    map.set(norm(item.url), label);
    map.set(baseName(item.url), label);
  }
  audioNames.value = map;
}

export const audioLabel = (ref: string): string =>
  audioNames.value.get(norm(ref)) ??
  audioNames.value.get(baseName(ref)) ??
  baseName(ref).replace(/\.[^.]+$/, "");

/** 把配置里的路径或文件名解析为当前存在的音频路径 */
function resolveRefs(refs: string[], urls: string[]): string[] {
  return refs
    .map(
      (ref) =>
        urls.find((u) => norm(u) === norm(ref)) ?? urls.find((u) => baseName(u) === baseName(ref)),
    )
    .filter((u): u is string => Boolean(u));
}

type MusicSource = "agent" | "scene" | "time";
const PRIORITY: Record<MusicSource, number> = { agent: 3, scene: 2, time: 1 };

/** 当前曲目来自哪个自动来源；玩家或剧本换歌后清空 */
let musicSource: MusicSource | null = null;
let autoTrack: string | null = null;
const autoPlaylist = ref<string[]>([]);

/** 自动歌单只有一首时由播放层单曲循环 */
export const autoLoopSingle = computed(() => autoPlaylist.value.length === 1);

function releaseMusicSource() {
  musicSource = null;
  autoTrack = null;
  autoPlaylist.value = [];
}

/** 当前曲目播完时，自动歌单里的下一首；不在自动歌单中时返回 null 交给原有逻辑 */
export function nextAutoTrack(): string | null {
  const list = autoPlaylist.value;
  if (!musicSource || list.length < 2) return null;
  const uiStore = useUIStore();
  const index = list.indexOf(uiStore.currentBackgroundMusic);
  autoTrack =
    uiStore.bgMusicMode === "random"
      ? list[Math.floor(Math.random() * list.length)]
      : list[(index + 1) % list.length];
  return autoTrack;
}

function applyMusic(source: MusicSource, tracks: string[]) {
  if (!tracks.length) return;
  if (musicSource && PRIORITY[musicSource] > PRIORITY[source]) return;
  const uiStore = useUIStore();
  musicSource = source;
  autoPlaylist.value = tracks;
  const current = uiStore.currentBackgroundMusic;
  const playing = tracks.find((t) => norm(t) === norm(current));
  if (playing) {
    autoTrack = current;
    return;
  }
  autoTrack =
    uiStore.bgMusicMode === "random"
      ? tracks[Math.floor(Math.random() * tracks.length)]
      : tracks[0];
  uiStore.currentBackgroundMusic = autoTrack;
  uiStore.bgMusicStoped = false;
}

function minutesOf(hhmm: string): number {
  const [h, m] = hhmm.split(":").map(Number);
  return (h || 0) * 60 + (m || 0);
}

function activeSlot(slots: TimeSlot[]): TimeSlot | null {
  const now = new Date();
  const minute = now.getHours() * 60 + now.getMinutes();
  return (
    slots.find((slot) => {
      const start = minutesOf(slot.start);
      const end = minutesOf(slot.end);
      return start <= end ? minute >= start && minute < end : minute >= start || minute < end;
    }) ?? null
  );
}

let started = false;

/** 启动控制器，只在主窗口调用一次 */
export function startSmartMusic() {
  if (started) return;
  started = true;
  const uiStore = useUIStore();
  const gameStore = useGameStore();
  const settingsStore = useSettingsStore();
  const config = smartMusicConfig;

  // 会话初始化前不动手：否则主菜单阶段加的轨道会抢先写回配置，覆盖上次会话保存的环境音
  const active = () => config.value.enabled && gameStore.initialized && !gameStore.runningScript;

  // 别人改了曲目（玩家点歌、剧本、存档恢复）即不再视为自动选择
  watch(
    () => uiStore.currentBackgroundMusic,
    (url) => {
      if (url !== autoTrack) releaseMusicSource();
    },
  );

  // ---- 场景 / 天气 / 粒子 ----
  const managedAmbients = new Set<string>();
  let lastEnvMusic = "";

  function releaseAmbients() {
    for (const src of managedAmbients) {
      const track = uiStore.ambientTracks.find((t) => norm(t.src) === src);
      if (track) uiStore.removeAmbientTrack(track.id);
    }
    managedAmbients.clear();
  }

  let envSeq = 0;
  async function evaluateEnv() {
    const seq = ++envSeq;
    const generation = gameStore.generation;
    if (!active() || !config.value.ambience.enabled) {
      releaseAmbients();
      lastEnvMusic = "";
      if (musicSource === "scene") releaseMusicSource();
      return;
    }
    const bindings = config.value.ambience.bindings;
    const keys = [
      gameStore.currentScene?.id ? bindingKey("scene", gameStore.currentScene.id) : "",
      bindingKey("weather", settingsStore.weatherEffect),
      bindingKey("particle", settingsStore.backgroundEffect),
    ];
    const matched = keys.map((k) => bindings[k]).filter((b): b is AudioBinding => Boolean(b));
    const { currentBackgroundMusic, ambientTracks } = uiStore;
    const [musics, ambients] = await Promise.all([
      musicGetAll().catch(() => []),
      ambientGetAll().catch(() => []),
    ]);
    if (
      seq !== envSeq ||
      generation !== gameStore.generation ||
      ambientTracks !== uiStore.ambientTracks
    )
      return;

    const ambientItems = new Map(ambients.map((a) => [a.url, a]));
    const desired = resolveRefs(
      [...new Set(matched.flatMap((b) => b.ambients))],
      ambients.map((a) => a.url),
    );
    const desiredKeys = new Set(desired.map(norm));
    for (const src of [...managedAmbients]) {
      if (desiredKeys.has(src)) continue;
      const track = uiStore.ambientTracks.find((t) => norm(t.src) === src);
      if (track) uiStore.removeAmbientTrack(track.id);
      managedAmbients.delete(src);
    }
    for (const url of desired) {
      const key = norm(url);
      if (managedAmbients.has(key) && uiStore.ambientTracks.some((t) => norm(t.src) === key))
        continue;
      const item = ambientItems.get(url);
      uiStore.addAmbientTrack({
        src: url,
        name: item?.alias || item?.name,
        volume: 100,
        loop: true,
        fade: true,
      });
      managedAmbients.add(key);
    }

    const music = resolveRefs(
      matched.find((b) => b.music.length)?.music ?? [],
      musics.map((m) => m.url),
    );
    const signature = music.join("|");
    if (signature === lastEnvMusic || currentBackgroundMusic !== uiStore.currentBackgroundMusic)
      return;
    lastEnvMusic = signature;
    if (music.length) applyMusic("scene", music);
    else if (musicSource === "scene") releaseMusicSource();
  }

  // ---- 时段 ----
  let lastSlotKey = "";
  async function evaluateTime() {
    if (!active() || !config.value.timeSlots.enabled) {
      lastSlotKey = "";
      if (musicSource === "time") releaseMusicSource();
      return;
    }
    const slot = activeSlot(config.value.timeSlots.slots);
    const key = slot ? `${slot.start}-${slot.end}:${slot.music.join("|")}` : "";
    if (key === lastSlotKey) return;
    lastSlotKey = key;
    if (!slot) {
      if (musicSource === "time") releaseMusicSource();
      return;
    }
    const generation = gameStore.generation;
    const track = uiStore.currentBackgroundMusic;
    const musics = await musicGetAll().catch(() => []);
    if (
      generation !== gameStore.generation ||
      key !== lastSlotKey ||
      track !== uiStore.currentBackgroundMusic
    )
      return;
    applyMusic(
      "time",
      resolveRefs(
        slot.music,
        musics.map((m) => m.url),
      ),
    );
  }

  // 自动选曲保留玩家暂停状态，明确点播时恢复播放。
  void listen<{ url: string; resume: boolean; playbackSpeed?: number; generation?: number }>(
    "smart-music:agent-pick",
    ({ payload }) => {
      const { url, resume, playbackSpeed, generation } = payload;
      if (generation != null && generation !== gameStore.generation) return;
      if (url && active()) {
        applyMusic("agent", [url]);
      } else {
        releaseMusicSource();
        uiStore.currentBackgroundMusic = url || "None";
      }
      uiStore.bgMusicStoped = !url;
      uiStore.bgMusicPlaybackRate = playbackSpeed ?? 1;
      if (resume) uiStore.bgMusicPaused = false;
    },
  );

  void loadSmartMusicConfig().then(() => {
    watch(
      [
        () => gameStore.currentScene?.id,
        () => settingsStore.weatherEffect,
        () => settingsStore.backgroundEffect,
        () => Boolean(gameStore.runningScript),
        () => config.value.enabled,
        () => config.value.ambience,
      ],
      () => void evaluateEnv(),
      { deep: true, immediate: true },
    );
    watch(
      [
        () => Boolean(gameStore.runningScript),
        () => config.value.enabled,
        () => config.value.timeSlots,
      ],
      () => void evaluateTime(),
      { deep: true, immediate: true },
    );
    window.setInterval(() => void evaluateTime(), 30_000);
    window.addEventListener("smart-music:resync", () => {
      lastEnvMusic = "";
      lastSlotKey = "";
      void evaluateEnv();
      void evaluateTime();
    });
  });
}
