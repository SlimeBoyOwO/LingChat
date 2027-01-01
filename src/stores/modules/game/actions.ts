import type { GameState, GameMessage, GameRole } from "./state";
import { getGameInfo } from "../../../api/services/game-info";
import type { GameLineInit, WebInitData } from "../../../api/services/game-info";
import { getRoleInfo } from "../../../api/services/character";
import { useUIStore } from "../ui/ui";
import { useSettingsStore } from "../settings";
import { useLetterStore } from "../letter";
import type { SceneInfo } from "@/api/services/scene";
import { canonicalEffectKey } from "@/components/game/standard/particles";
import { invoke } from "@tauri-apps/api/core";

export const actions = {
  appendGameMessage(this: GameState, message: GameMessage) {
    this.dialogHistory.push({
      ...message,
      timestamp: Date.now(),
    });
  },

  setGameMessages(this: GameState, messages: GameMessage[]) {
    this.dialogHistory = messages;
  },

  async initializeGame(this: GameState) {
    try {
      const gameInfo = await getGameInfo();
      applyWebInitData(this, gameInfo);
      invoke("notify_player_entry").catch((err) =>
        console.warn("[Entry] 问候触发失败（非致命）:", err),
      );
      return gameInfo;
    } catch (error) {
      console.error("初始化游戏信息失败:", error);
      throw error;
    }
  },

  async getOrCreateGameRole(this: GameState, role_id: number): Promise<GameRole> {
    if (this.gameRoles[role_id]) {
      return this.gameRoles[role_id];
    }
    try {
      const roleInfo = await getRoleInfo(role_id);
      this.gameRoles[role_id] = {
        roleId: roleInfo.character_id,
        roleName: roleInfo.ai_name,
        roleSubTitle: roleInfo.ai_subtitle,
        thinkMessage: roleInfo.thinking_message,
        scale: roleInfo.scale,
        offsetX: roleInfo.offset_x,
        offsetY: roleInfo.offset_y,
        scaleP: roleInfo.scale_p,
        offsetXP: roleInfo.offset_x_p,
        offsetYP: roleInfo.offset_y_p,
        bubbleLeft: roleInfo.bubble_left,
        bubbleTop: roleInfo.bubble_top,
        clothes: roleInfo.clothes,
        clothesName: roleInfo.clothes_name,
        avatarMode: roleInfo.avatar_mode,
        bodyPart: roleInfo.body_part,
        live2d: roleInfo.live2d,
        avatarModeP: roleInfo.avatar_mode_p,
        petFrameless: roleInfo.pet_frameless,
        character_folder: roleInfo.character_folder,
        emotion: "正常",
        originalEmotion: "正常",
        show: true,
      };
      return this.gameRoles[role_id];
    } catch (error) {
      console.error("游戏角色信息获取失败:", error);
      throw error;
    }
  },

  /** 标记进入剧情模式（用于控制UI显示：隐藏番茄钟/日程等） */
  enterStoryMode(this: GameState, scriptName: string = "unknown") {
    this.currentChoices = [];
    this.freeDialogueInfo = null;
    this.runningScript = {
      scriptName,
      currentChapterName: "",
      isRunning: true,
    };
    const uiStore = useUIStore();
    uiStore.bgMusicMode = "loop-single";
    // 新剧本从玩家偏好起步，之后由 music 事件按需覆盖
    uiStore.resetBgmScriptOverrides();
  },

  /** 标记退出剧情模式，回到自由对话模式 */
  exitStoryMode(this: GameState) {
    this.runningScript = null;
    this.currentChoices = [];
    this.freeDialogueInfo = null;
    // 剧本期间对 BGM 的音量/循环/淡变覆盖一并回落，避免离开剧情后仍被压低
    useUIStore().resetBgmScriptOverrides();
  },

  // 设置当前场景（仅更新 store，不调用 API）
  setCurrentScene(this: GameState, scene: SceneInfo | null) {
    this.currentScene = scene;
  },

  /** 标记 LoadingTransition 启动动画已完成（§1.9 门控：动画期间不启动 ASR） */
  setLoadingComplete(this: GameState, v: boolean) {
    this.loadingComplete = v;
  },

  // 清除场景（更新 store，API 调用由组件负责）
  clearCurrentScene(this: GameState) {
    this.currentScene = null;
  },

  /**
   * 收集写档载荷：截图（必要时等正在进行的截图）+ 剧本阅读锚点 + 玩家画面。
   * 锚点缺失时不下发这几个字段，后端回退引擎当前进度。
   */
  async collectSaveProgress(this: GameState): Promise<Record<string, unknown>> {
    let screenshotPath = this.latestScreenshot;
    if (!screenshotPath && this.screenshotPending) {
      screenshotPath = await this.screenshotPending;
    }
    const cursor = this.scriptReadCursor;
    if (!cursor) return { screenshotPath };
    // 当前正在读的这句原文：引擎的进度广播先于台词事件，单靠 lineCount 会慢一句，
    // 存档预览与截断都以这句为准。停在输入态时末条可能是玩家刚发的消息/空收尾，
    // 倒序找最近一条有内容的角色台词或旁白作为展示台词。
    const lastShown = [...this.dialogHistory]
      .reverse()
      .find((m) => (m.content ?? "").trim() && m.displayName !== this.userName);
    const currentLine =
      lastShown?.content ?? this.dialogHistory[this.dialogHistory.length - 1]?.content ?? "";
    return {
      screenshotPath,
      playerChapter: cursor.chapter,
      playerEventIndex: cursor.eventIndex,
      playerLineCount: cursor.lineCount,
      playerVarsJson: JSON.stringify(cursor.vars),
      playerCurrentLine: currentLine,
      // 画面锚点：让存档快照对齐玩家位置，而不是引擎预生成跑到的位置
      playerBackground: useUIStore().currentBackground,
      playerPresentRoleIds: [...this.presentRoleIds],
    };
  },

  /** 截图主窗口（1 次 IPC，0 次窗口枚举）。若已有截图进行中则复用同一个 Promise。 */
  async captureScreenshot(this: GameState): Promise<string | null> {
    // 已有截图进行中 → 复用
    if (this.screenshotPending) return this.screenshotPending;

    this.screenshotPending = (async () => {
      try {
        const filePath = await invoke<string>("capture_main_window_screenshot");
        if (!filePath) {
          console.warn("[Screenshot] capture_main_window_screenshot returned empty path");
          return null;
        }
        console.log("[Screenshot] Captured:", filePath);
        this.latestScreenshot = filePath;
        return filePath;
      } catch (err) {
        console.error("[Screenshot] Capture failed:", err);
        return null;
      } finally {
        this.screenshotPending = null;
      }
    })();

    return this.screenshotPending;
  },
};

/** 将 WebInitData 写入 GameState（init / 角色切换共用） */
export function applyWebInitData(state: GameState, gameInfo: WebInitData): void {
  // 会话换了，信纸跟着收起并换成新会话的
  useLetterStore().resetSession();
  const characterInfo = gameInfo.character_settings;
  const charId = characterInfo.character_id ?? 0;

  // 从 onstage_roles 填充 gameRoles（含主角 + 所有在场角色）
  state.gameRoles = {};
  for (const settings of gameInfo.onstage_roles) {
    const rid = settings.character_id ?? 0;
    if (rid === 0) continue;
    state.gameRoles[rid] = {
      roleId: rid,
      roleName: settings.ai_name,
      roleSubTitle: settings.ai_subtitle,
      thinkMessage: settings.thinking_message,
      scale: settings.scale,
      offsetX: settings.offset_x,
      offsetY: settings.offset_y,
      scaleP: settings.scale_p,
      offsetXP: settings.offset_x_p,
      offsetYP: settings.offset_y_p,
      bubbleLeft: settings.bubble_left,
      bubbleTop: settings.bubble_top,
      clothes: settings.clothes,
      clothesName: settings.clothes_name,
      avatarMode: settings.avatar_mode,
      bodyPart: settings.body_part,
      live2d: settings.live2d,
      avatarModeP: settings.avatar_mode_p,
      petFrameless: settings.pet_frameless,
      character_folder: settings.character_folder,
      affection: settings.affection ?? undefined,
      negative: settings.negative ?? undefined,
      emotion: "正常",
      originalEmotion: "正常",
      show: true,
    };
  }

  if (!state.gameRoles[charId] && charId !== 0) {
    state.gameRoles[charId] = {
      roleId: charId,
      roleName: characterInfo.ai_name,
      roleSubTitle: characterInfo.ai_subtitle,
      thinkMessage: characterInfo.thinking_message,
      scale: characterInfo.scale,
      offsetX: characterInfo.offset_x,
      offsetY: characterInfo.offset_y,
      scaleP: characterInfo.scale_p,
      offsetXP: characterInfo.offset_x_p,
      offsetYP: characterInfo.offset_y_p,
      bubbleLeft: characterInfo.bubble_left,
      bubbleTop: characterInfo.bubble_top,
      clothes: characterInfo.clothes,
      clothesName: characterInfo.clothes_name,
      avatarMode: characterInfo.avatar_mode,
      bodyPart: characterInfo.body_part,
      live2d: characterInfo.live2d,
      avatarModeP: characterInfo.avatar_mode_p,
      petFrameless: characterInfo.pet_frameless,
      character_folder: characterInfo.character_folder,
      affection: characterInfo.affection ?? undefined,
      negative: characterInfo.negative ?? undefined,
      emotion: "正常",
      originalEmotion: "正常",
      show: true,
    };
  }

  state.presentRoleIds =
    gameInfo.onstage_roles_ids.length > 0 ? [...gameInfo.onstage_roles_ids] : [charId];
  state.mainRoleId = charId;
  state.currentInteractRoleId = gameInfo.current_interact_role_id ?? charId;

  const uiStore = useUIStore();
  const settingsStore = useSettingsStore();

  // 「我」的名字来自身份卡；旧后端不返回时回退到 character_settings
  state.playerRoleId = gameInfo.player_role_id ?? null;
  state.playerPrompt = gameInfo.player_identity?.prompt ?? "";
  state.userName = gameInfo.player_identity?.name || characterInfo.user_name;
  state.userSubtitle = gameInfo.player_identity?.subtitle ?? characterInfo.user_subtitle;
  state.activeSaveId = gameInfo.active_save_id ?? null;

  uiStore.showCharacterTitle = characterInfo.ai_name;
  uiStore.showCharacterSubtitle = characterInfo.ai_subtitle;

  if (gameInfo.background !== "") uiStore.setCurrentBackground(gameInfo.background);
  // 存档里只存了一个特效值，落到氛围层还是天气层由注册表决定（同剧本事件）
  if (gameInfo.background_effect !== "")
    uiStore.applyEffectValue(
      canonicalEffectKey(gameInfo.background_effect) ?? gameInfo.background_effect,
    );
  // 天气层单独恢复。只在它是一个具体天气时覆盖，旧存档缺这个字段（"None"）时
  // 保留上面按单值分流的结果，避免把旧档里的天气特效清掉
  if (gameInfo.weather_effect && !["", "None", "none"].includes(gameInfo.weather_effect))
    settingsStore.setWeatherEffect(gameInfo.weather_effect);

  // 恢复背景音乐：用户上次手动选择优先于场景/剧本设定
  if (gameInfo.last_bgm_track && gameInfo.last_bgm_track !== "None") {
    uiStore.currentBackgroundMusic = gameInfo.last_bgm_track;
  } else if (gameInfo.background_music !== "") {
    uiStore.currentBackgroundMusic = gameInfo.background_music;
  }
  if (gameInfo.last_bgm_paused != null) {
    uiStore.bgMusicPaused = gameInfo.last_bgm_paused;
  }
  if (gameInfo.last_bgm_mode) {
    uiStore.bgMusicMode = gameInfo.last_bgm_mode as "loop-single" | "loop-list" | "random";
  }

  // 恢复上次的环境音轨道（保留各自的播放/暂停状态）。只在冷启动时恢复：切换角色、读档等
  // 会重新初始化，此时正在播的轨道就是保存的那份，覆盖会打断播放
  if (gameInfo.last_ambient_tracks && uiStore.ambientTracks.length === 0) {
    try {
      const tracks = JSON.parse(gameInfo.last_ambient_tracks);
      if (Array.isArray(tracks) && tracks.length > 0) {
        uiStore.ambientTracks = tracks.map((t: any) => ({ ...t, paused: t.paused ?? false }));
      }
    } catch (e) {
      console.warn("解析环境音轨道数据失败:", e);
    }
  }

  // 同步场景感知开关
  settingsStore.setSceneAwarenessEnabled(gameInfo.scene_awareness_enabled);

  // 恢复场景状态
  if (gameInfo.current_scene) {
    state.currentScene = gameInfo.current_scene;
  }

  if (gameInfo.lines && gameInfo.lines.length > 0) {
    state.dialogHistory = convertInitLines(gameInfo.lines);
  } else {
    state.dialogHistory = [];
  }

  // 剧情模式标记不随 init data 传递，而换角色 / 重新 init 都是会话边界：
  // 后端此刻已把旧剧本停掉，前端的章节名与选项按钮也必须一起清掉，
  // 否则会挂在新角色界面上继续可点（issue #698）。读档与清空对话
  // 本来就在本函数之后显式 enterStoryMode / exitStoryMode，不受影响。
  state.runningScript = null;
  state.currentChoices = [];
  state.freeDialogueInfo = null;

  state.initialized = true;
  // 会话恢复会覆盖曲目，通知智能音乐按当前场景与时段重新挑选
  window.dispatchEvent(new Event("smart-music:resync"));
}

/**
 * 去掉玩家侧记录里的系统注入内容：按层级配对大括号，括号内（含嵌套）全部丢弃，
 * 落单的右括号也一并去掉，保证系统提示不会残留在界面上。
 */
export function stripSystemBraces(text: string): string {
  let depth = 0;
  let out = "";
  for (const ch of text) {
    if (ch === "{") depth++;
    else if (ch === "}") depth = Math.max(0, depth - 1);
    else if (depth === 0) out += ch;
  }
  return out.trim();
}

/** 将 Rust GameLineInit 转换为前端 GameMessage 列表 */
export function convertInitLines(lines: GameLineInit[]): GameMessage[] {
  // 工具调用载体行（content 为空 + tool_call）只承载协议，不显示，也不参与 isFinal 判定
  const filtered = lines.filter(
    (line) =>
      line.attribute !== "system" &&
      line.attribute !== "tool" &&
      !(line.attribute === "assistant" && line.content.trim() === ""),
  );

  return filtered.map((line, index, array) => {
    // AI 台词沿用与后端补生成语音计数一致的非贪婪规则，避免序号漂移
    const filteredContent =
      line.attribute === "user"
        ? stripSystemBraces(line.content)
        : line.content.replace(/\{[\s\S]*?\}/g, "").trim();

    const isLast = index === array.length - 1;
    const nextLine = isLast ? null : array[index + 1];
    let isFinal = false;
    if (line.attribute === "assistant") {
      if (isLast || nextLine?.attribute === "user") {
        isFinal = true;
      }
    }

    return {
      type: (line.attribute === "user" ? "message" : "reply") as "message" | "reply",
      displayName: line.display_name || "",
      content: filteredContent,
      emotion: line.predicted_emotion || undefined,
      audioFile: line.audio_file || undefined,
      isFinal,
      motionText: line.action_content || undefined,
      originalTag: line.original_emotion || undefined,
      timestamp: Date.now(),
      userMessageSeq: line.user_message_seq ?? undefined,
      thinking: line.thinking || undefined,
      ttsText: line.tts_content || undefined,
      senderRoleId: line.sender_role_id,
    };
  });
}
