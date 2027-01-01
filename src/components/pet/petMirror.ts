/** 主窗口 → 桌宠窗的投影镜像：主窗口是事件队列与对话状态机的权威，
 * 桌宠窗不消费 ai:reply，只应用镜像渲染（经 Rust 中继 pet_emit_mirror 存储+广播）。 */
export interface PetMirror {
  status: string;
  line: string;
  /** 台词序号，由主窗口单调发号，桌宠窗用于区分渲染的是哪一句 */
  lineId: number;
  title: string;
  subtitle: string;
  emotion: string;
  motionText: string;
  avatarAudio: string;
  textSpeed: number;
  thinkingLength: number;
  /** 主窗口事件队列剩余长度：与 status 一起判定「这一轮播完没有」 */
  queueLength: number;
  playerName: string;
  presentRoleIds: number[];
  currentRoleId: number;
  roleEmotion: string;
  roleOriginalEmotion: string;
  notification: { isVisible: boolean; title: string; message: string; type: string };
}

export const PET_MIRROR_EVENT = "pet:mirror";

/** Rust → 桌宠窗：窗口显示（含复用再显示），前端据此归零本地状态并重新播种镜像 */
export const PET_SHOWN_EVENT = "pet:shown";

/** Rust → 主窗口：桌宠已退出，主窗口据此清除 petMode 标志 */
export const PET_EXITED_EVENT = "pet:exited";

/** 桌宠窗 → 主窗口：请求推进事件队列（点击/自动推进的最终落点） */
export const PET_ADVANCE_EVENT = "pet:advance";

/** 桌宠窗 → 主窗口：发送玩家文本（分支判定与玩家占位以主窗口 store 为权威） */
export const PET_SEND_EVENT = "pet:send";

/** 桌宠窗 → 主窗口：输入框草稿有无（主动对话投放门控之一） */
export const PET_INPUT_TEXT_EVENT = "pet:input-has-text";
