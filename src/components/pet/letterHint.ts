/**
 * 桌宠侧的信纸未读提示状态（只在桌宠窗生效，正文仍由主窗口的信纸面板展示）。
 *
 * 卡片从头像右上浮出，停留 LETTER_HINT_CARD_MS 后缩成常驻角标；点击即收起。
 * 重新进入桌宠模式时清零：用户回主对话那刻信纸面板已经开在对应页，
 * 下次进桌宠不该再挂一条已读过的未读标记。
 */
import { ref } from "vue";

/** 后端 letter:show 的载荷（page 从 0 起） */
export interface LetterHintPayload {
  page: number;
  total?: number;
  title?: string;
  kind?: string;
}

export type LetterHintPhase = "hidden" | "card" | "badge";

/** 卡片停留时长，到点缩成角标 */
const LETTER_HINT_CARD_MS = 5200;

export const letterHintPhase = ref<LetterHintPhase>("hidden");
export const letterHintPage = ref(0);
export const letterHintTotal = ref(0);
export const letterHintTitle = ref("");
export const letterHintUpdate = ref(false);
/** 每次提示递增：卡片靠它作 key 重挂载，连续来信才能重播入场动画 */
export const letterHintSeq = ref(0);

let collapseTimer: number | undefined;

function stopCollapseTimer() {
  if (collapseTimer !== undefined) {
    window.clearTimeout(collapseTimer);
    collapseTimer = undefined;
  }
}

/**
 * 显示提示卡。
 * 桌宠窗隐藏时来信说明用户就在主对话里（面板已经自己打开了），不再打扰。
 */
export function showLetterHint(payload: LetterHintPayload) {
  if (document.hidden) return;
  const page = Number(payload.page);
  letterHintPage.value = Number.isFinite(page) && page >= 0 ? page : 0;
  const total = Number(payload.total);
  letterHintTotal.value = total > letterHintPage.value ? total : letterHintPage.value + 1;
  letterHintTitle.value = typeof payload.title === "string" ? payload.title.trim() : "";
  letterHintUpdate.value = payload.kind === "update";
  letterHintSeq.value += 1;
  letterHintPhase.value = "card";
  stopCollapseTimer();
  collapseTimer = window.setTimeout(() => {
    collapseTimer = undefined;
    if (letterHintPhase.value === "card") letterHintPhase.value = "badge";
  }, LETTER_HINT_CARD_MS);
}

/** 收起（点击查看 / 会话边界）：卡片和角标都算已知晓。 */
export function clearLetterHint() {
  stopCollapseTimer();
  letterHintPhase.value = "hidden";
}
