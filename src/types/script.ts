export interface ScriptEvent {
  type: string;
  duration: number;
  isFinal?: boolean;
}

export interface ScriptChapterChangeEvent extends ScriptEvent {
  type: "chapter_change";
  chapterName: string;
}

export interface ScriptNarrationEvent extends ScriptEvent {
  type: "narration";
  text: string;
  displayName?: string;
  sceneId?: string;
}

export interface ScriptPlayerEvent extends ScriptEvent {
  type: "player";
  text: string;
  displayName?: string;
  displaySubtitle?: string;
  emotion?: string;
}

export interface ScriptDialogueEvent extends ScriptEvent {
  type: "reply";
  character?: string;
  roleId: number;
  emotion: string;
  originalTag: string;
  message: string;
  motionText: string;
  ttsText?: string;
  audioFile?: string;
  originalMessage: string;
  displayName?: string;
  displaySubtitle?: string;
  /** 触发此回复的用户消息序号（1-indexed） */
  userMessageSeq?: number;
  /** 本轮生成的思考链（仅最后一帧携带） */
  thinking?: string;
}

export interface ScriptThinkingEvent extends ScriptEvent {
  type: "thinking";
  isThinking: boolean;
}

export interface ScriptFreeDialogueEvent extends ScriptEvent {
  type: "free_dialogue";
  switch: boolean;
  maxRounds: number;
  endLine?: string;
}

export interface ScriptBackgroundEvent extends ScriptEvent {
  type: "background";
  imagePath: string;
  transition: number;
}

export interface ScriptPresentPicEvent extends ScriptEvent {
  type: "present_pic";
  imagePath: string;
  scale: number;
}

export interface ScriptBackgroundEffectEvent extends ScriptEvent {
  type: "background_effect";
  effect: string;
}

export interface ScriptWeatherEvent extends ScriptEvent {
  type: "weather";
  effect: string;
}

export interface ScriptSoundEvent extends ScriptEvent {
  type: "sound";
  soundPath: string;
}

export interface ScriptMusicEvent extends ScriptEvent {
  type: "music";
  musicPath: string;
  /** 播放速度倍率（1.0 原速）；未设置时前端按 1.0 处理 */
  playbackSpeed?: number;
  /** 剧本覆盖音量 0-100；未设置时沿用玩家全局背景音音量 */
  volume?: number;
  /** 剧本覆盖是否循环；未设置时沿用玩家全局播放模式 */
  loop?: boolean;
  /** 显式停止当前 BGM（对齐 ambient 的 stop 约定） */
  stop?: boolean;
  /** 淡入淡出：fade 开关 + 可选 fadeIn/fadeOut 毫秒 */
  fade?: boolean;
  fadeIn?: number;
  fadeOut?: number;
}

/** 环境音事件 —— 循环持续的场景音效，与 BGM 共存 */
export interface ScriptAmbientEvent extends ScriptEvent {
  type: "ambient";
  ambientPath: string;
  /** 单轨音量 0-100，默认 100 */
  volume?: number;
  /** 是否循环，默认 true */
  loop?: boolean;
  /** 是否停止（true 时淡出停止），默认 false */
  stop?: boolean;
  /** 淡入淡出：fade 开关 + 可选 fadeIn/fadeOut 毫秒 */
  fade?: boolean;
  fadeIn?: number;
  fadeOut?: number;
}

export interface ScriptModifyCharacterEvent extends ScriptEvent {
  type: "modify_character";
  characterId: number;
  emotion?: string;
  action?: string;
  clothes?: string;
}

export interface ScriptInputEvent extends ScriptEvent {
  type: "input";
  hint: string;
}
export interface ScriptChoiceEvent extends ScriptEvent {
  type: "choice";
  choices: ScriptChoiceItem[];
  allowFree: boolean;
}
/** 单个选项。disabled 表示条件不满足不可选，reason 是作者写的锁定提示 */
export interface ScriptChoiceItem {
  text: string;
  disabled: boolean;
  reason?: string;
}
export interface ScriptEndEvent extends ScriptEvent {
  type: "script_end";
  /** false 表示剧本是因为出错被中止的，不应记为完成 */
  completed?: boolean;
}

/** 剧本阅读锚点 —— 引擎每执行一个事件前广播，队列播到它时玩家刚好读完之前的台词 */
export interface ScriptProgressEvent extends ScriptEvent {
  type: "progress";
  chapter: string;
  event_index: number;
  line_count: number;
  vars: Record<string, unknown>;
}

export interface ScriptErrorEvent extends ScriptEvent {
  type: "error";
  error_code?: string;
  message?: string;
}

export interface ScriptStatusResetEvent extends ScriptEvent {
  type: "status_reset";
  status?: string;
}

export type ScriptEventType =
  | ScriptNarrationEvent
  | ScriptDialogueEvent
  | ScriptBackgroundEvent
  | ScriptPlayerEvent
  | ScriptModifyCharacterEvent
  | ScriptBackgroundEffectEvent
  | ScriptWeatherEvent
  | ScriptMusicEvent
  | ScriptSoundEvent
  | ScriptAmbientEvent
  | ScriptInputEvent
  | ScriptErrorEvent
  | ScriptStatusResetEvent
  | ScriptThinkingEvent
  | ScriptChapterChangeEvent
  | ScriptEndEvent
  | ScriptChoiceEvent
  | ScriptPresentPicEvent
  | ScriptProgressEvent
  | ScriptFreeDialogueEvent;
