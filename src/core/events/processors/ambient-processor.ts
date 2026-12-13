/**
 * 环境音事件处理器
 * 处理剧本中的 ambient 事件，支持多轨并行环境音播放
 * 每轨独立音量控制，支持循环和淡出停止
 */
import type { IEventProcessor } from "../event-processor";
import type { ScriptAmbientEvent } from "../../../types";
import { useUIStore } from "../../../stores/modules/ui/ui";

export default class AmbientProcessor implements IEventProcessor {
  canHandle(eventType: string): boolean {
    return eventType === "ambient";
  }

  async processEvent(event: ScriptAmbientEvent): Promise<void> {
    useUIStore().applyAmbientTrack(event);
  }
}
