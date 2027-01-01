/**
 * 对话推进状态机 —— 主界面 GameDialog 与桌宠 DialogueBox 共用。
 *
 * 流程：打字中第一次点击先补全文本、不推进；显示完整后再推进事件队列 → 回调。
 * 队列落点缺省为本窗口 eventQueue；桌宠是投影窗（队列在主窗口），
 * 经 continueQueue 把推进桥接回主窗口。
 *
 * 动作文本随台词内联显示，只有主界面持有（`inlineMotion`）；桌宠不传即完全不介入。
 */
import { useUIStore } from "@/stores/modules/ui/ui";
import { eventQueue } from "@/core/events/event-queue";
import type { ComputedRef } from "vue";

export interface UseDialogAdvanceOptions {
  isTyping: ComputedRef<boolean>;
  /** 补全剩余字符（跳过打字动画） */
  finishTyping: () => void;
  /** 主界面：动作文本随台词内联显示，推进前清掉，等下一句重新写入 */
  inlineMotion?: boolean;
  /** 队列确实向前推进时回调（组件在此 emit player-continued / dialog-proceed） */
  onProceed?: (info: { isPlayerTrigger: boolean; needWait: boolean }) => void;
  /** 推进事件队列的落点，缺省为本窗口队列；桌宠投影窗传桥接实现，把推进发回主窗口 */
  continueQueue?: () => boolean;
}

export interface UseDialogAdvanceApi {
  /** 返回 needWait：true 表示队列还需等待（自动推进调度器据此决定要不要排下一轮） */
  continueDialog: (isPlayerTrigger: boolean) => boolean;
}

export function useDialogAdvance(o: UseDialogAdvanceOptions): UseDialogAdvanceApi {
  const uiStore = useUIStore();

  function continueDialog(isPlayerTrigger: boolean): boolean {
    // 打字中：第一次点击跳过动画、显示完整文本（finish 已修复为补全剩余字符）
    if (o.isTyping.value) {
      o.finishTyping();
      return false; // 先跳到末尾，不推进
    }

    // 动作文本已随台词一起显示，推进前清除
    if (o.inlineMotion) {
      uiStore.showCharacterMotionText = "";
    }

    const needWait = (o.continueQueue ?? (() => eventQueue.continue()))();
    if (!needWait) {
      o.onProceed?.({ isPlayerTrigger, needWait });
    }

    return needWait;
  }

  return { continueDialog };
}
