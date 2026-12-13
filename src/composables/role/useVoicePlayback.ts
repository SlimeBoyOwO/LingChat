/**
 * 角色语音（TTS）播放管线 —— 主界面（game/standard）与桌宠（pet）共用。
 *
 * 此前两个 GameRolesStage.vue 各有一份近乎逐字的实现。差异只有一处冗余判断
 * （主界面在已提前 return 的分支之后又判断了一次 `newAudio !== "None"`），
 * 已按统一后的形式收敛。
 *
 * 关键契约：TTS 播放期间必须 setVoicePlaying(true)。外放的 AI 语音会被麦克风
 * 收进去，不置位的话 ASR 会把 AI 自己的话当成用户输入。
 */
import { onUnmounted, ref, watch, type Ref } from "vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import { getVoiceAudio } from "@/api/services/game-info";
import { isPluginVoicePlaybackActive } from "@/api/services/plugins";
import { setVoicePlaying } from "@/composables/asr";
import { unlockAchievement } from "@/api/services/achievement";

export interface UseVoicePlaybackOptions {
  /** 模板里的 `<audio ref>` */
  audioRef: Ref<HTMLAudioElement | null>;
  /** 开始加载时通知自动推进等待语音。 */
  onStarted?: () => void;
  /**
   * 本条语音「确定不会再播了」时触发一次 —— 组件在此 emit("audio-ended")。
   * 连续换源等最后一条结束。收到 "None"、获取失败、play() 被拒或卸载时也补报，
   * 否则下游（自动推进调度器）会永久卡住。
   */
  onEnded?: (failed: boolean) => void;
  /**
   * 是否允许插件接管播放（本机静音、由插件把音频送到外部程序）。默认 true；
   * 剧本编辑器的试玩层要传 false —— 试玩流不会发到游戏里，静音就没人播了。
   */
  respectPluginVoicePlayback?: boolean;
}

export interface UseVoicePlaybackApi {
  /** 当前语音的 data URL，供 Live2DStage 做口型同步 */
  voiceDataUrl: Ref<string>;
  /** 绑定到 `<audio>` 的 @ended */
  onAudioEnded: () => void;
}

export function useVoicePlayback(options: UseVoicePlaybackOptions): UseVoicePlaybackApi {
  const { audioRef, onStarted, onEnded } = options;
  const respectPluginVoicePlayback = options.respectPluginVoicePlayback ?? true;
  const uiStore = useUIStore();

  const voiceDataUrl = ref("");
  /** 当前这句是否由插件接管播放：照常播以维持时序，只是音量压到 0。 */
  const mutedForPlugin = ref(false);

  // 从请求音频到播放结束都需要等待，旧请求的结果不能覆盖新语音。
  let playing = false;
  let activeSrc = "";
  const emitEndedOnce = (failed = false) => {
    if (!playing) return;
    playing = false;
    activeSrc = "";
    setVoicePlaying(false);
    onEnded?.(failed);
  };

  /** 停止播放并复位，同时解除 ASR 禁用 */
  const stopAudio = () => {
    // 元素可能还没挂上，但「结束」仍要上报，不能在这里早退
    if (audioRef.value) {
      audioRef.value.pause();
      audioRef.value.currentTime = 0;
    }
    emitEndedOnce();
  };

  // 监听 UI Store 的音频播放指令
  watch(
    () => uiStore.currentAvatarAudio,
    async (newAudio, _, onCleanup) => {
      let stale = false;
      onCleanup(() => {
        stale = true;
      });
      const audio = audioRef.value;
      if (!audio) return emitEndedOnce(true);

      // 'None' 表示停止当前播放
      if (newAudio === "None" || !newAudio) {
        voiceDataUrl.value = "";
        mutedForPlugin.value = false;
        stopAudio();
        return;
      }

      // 前置播放锁（审查 M4）：watch 触发即占位 voicePlaying——getVoiceAudio
      // 网络等待（100-500ms）与 play() 微任务延迟期间 ASR 不得触发录音
      //（TTS 已传出但 voicePlaying 未置位 → 会录进 AI 自己的话）
      setVoicePlaying(true);
      audio.pause();
      activeSrc = "";
      playing = true;
      onStarted?.();
      try {
        // 与取音频并行问一次：插件接管播放时本机仍照常播放，只把音量置 0，
        // 这样 audio-started/ended、自动推进与 ASR 门控都与平时一致。
        const [dataUrl, takenOver] = await Promise.all([
          getVoiceAudio(newAudio),
          respectPluginVoicePlayback
            ? isPluginVoicePlaybackActive().catch(() => false)
            : Promise.resolve(false),
        ]);
        if (stale) return;
        if (audio !== audioRef.value) return emitEndedOnce(true);
        mutedForPlugin.value = takenOver;
        voiceDataUrl.value = dataUrl;
        audioRef.value.src = dataUrl;
        activeSrc = audioRef.value.src;
        audioRef.value.load();
        audioRef.value.volume = takenOver ? 0 : uiStore.characterVolume / 100;
        // TTS 播放中 ASR 禁用（外放 TTS 进麦克风会误识别 AI 自己的话）
        audioRef.value
          .play()
          .then(() => {
            if (stale) return;
            if (!takenOver) unlockAchievement("first_voice").catch(console.error);
          })
          .catch((e) => {
            if (stale) return;
            console.error("播放失败", e);
            emitEndedOnce(true); // 终态：本条不会再播完，必须放行下游
          });
      } catch (e) {
        if (stale) return;
        console.error("获取语音文件失败:", e);
        // 获取失败：播放不会发生 → 解除前置锁，否则 ASR 门控永久卡死
        mutedForPlugin.value = false;
        emitEndedOnce(true);
      }
    },
    { flush: "sync" },
  );

  // 音量设置变化时，对正在播放的语音实时生效；插件接管播放期间保持静音
  watch(
    () => uiStore.characterVolume,
    (v) => {
      if (audioRef.value && !mutedForPlugin.value) audioRef.value.volume = v / 100;
    },
  );

  // 模板的 @ended / @error 都走同一个出口，否则两者先后触发会报两次
  const onAudioEnded = () => {
    const audio = audioRef.value;
    if (!audio || !activeSrc) return;
    if (audio.error && audio.src === activeSrc) emitEndedOnce(true);
    else if (audio.ended && audio.currentSrc === activeSrc) emitEndedOnce();
  };

  // 路由切换（/chat ↔ /pet）销毁 audio 元素 → 播放被浏览器终止，ended 不触发：
  // 必须主动复位 voicePlaying，否则 ASR 第 12 项门控（TTS 播放中禁用）永久卡死，
  // PTT/mic/auto 全部静默失效直到下一次 TTS 自然播完。结束回报同理要补。
  onUnmounted(() => {
    emitEndedOnce(true);
  });

  return { voiceDataUrl, onAudioEnded };
}
