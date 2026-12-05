import { h } from "vue";
import type { ImageProfile } from "@/api/services/image-generation";
import type { LlmCategory, LlmProviderConfig } from "@/api/services/llm-providers";

/** 模型管理右侧面板的内容：大模型编辑 / 测试，或生图供应商面板 */
export type ProviderPanel =
  | { kind: "edit"; provider: LlmProviderConfig | null; category: LlmCategory }
  | { kind: "test"; provider: LlmProviderConfig }
  | { kind: "image"; mode: "edit" | "test"; item: ImageProfile | null };

export const selectClass =
  "focus:border-brand w-full cursor-pointer appearance-none rounded-lg border border-white/20 bg-white/10 py-2 pr-8 pl-3 text-sm text-white transition-colors outline-none disabled:cursor-not-allowed disabled:opacity-50";

/** 下拉框右侧的箭头，父元素需为 relative */
export const SelectChevron = () =>
  h("div", { class: "pointer-events-none absolute inset-y-0 right-0 flex items-center pr-2.5" }, [
    h(
      "svg",
      {
        class: "h-4 w-4 text-white/40",
        fill: "none",
        stroke: "currentColor",
        viewBox: "0 0 24 24",
      },
      [
        h("path", {
          "stroke-linecap": "round",
          "stroke-linejoin": "round",
          "stroke-width": "2",
          d: "M19 9l-7 7-7-7",
        }),
      ],
    ),
  ]);
