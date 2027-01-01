<template>
  <div
    class="flex w-full flex-col items-center"
    :style="{
      '--pet-ui-scale': scale,
      paddingLeft: px(CHAT_INSET),
      paddingRight: px(CHAT_INSET),
    }"
  >
    <!-- 对话/输入共用容器：上栏「名字 | 称号 | 情绪」，下栏台词或输入框。
         深蓝墨色实底压住桌面背景，内描边与顶部高光做玻璃厚度 -->
    <Transition name="chat-box">
      <div
        v-show="visible"
        ref="boxEl"
        class="pet-chat-box relative flex w-full flex-col overflow-hidden"
        :class="speaking ? 'cursor-pointer' : ''"
        :style="{
          minHeight: px(BOX_MIN_H),
          marginTop: px(BOX_GAP),
          borderRadius: px(BOX_RADIUS),
        }"
        @click="speaking && emit('advance')"
      >
        <div class="pet-chat-bg absolute inset-0" :style="{ borderRadius: px(BOX_RADIUS) }"></div>

        <div class="relative flex flex-1 flex-col">
          <!-- 上栏：说话态是台词的说话人；输入态主窗口已把身份切成玩家 -->
          <div
            class="flex items-center gap-[calc(6px*var(--pet-ui-scale,1))] px-[calc(13px*var(--pet-ui-scale,1))] pt-[calc(9px*var(--pet-ui-scale,1))] pb-[calc(6px*var(--pet-ui-scale,1))]"
          >
            <span class="truncate text-[calc(13px*var(--pet-ui-scale,1))] font-medium text-white">{{
              displayName
            }}</span>
            <span v-if="subtitle" class="h-[0.9em] w-px shrink-0 bg-white/15"></span>
            <span
              v-if="subtitle"
              class="truncate text-[calc(11px*var(--pet-ui-scale,1))] font-medium text-(--accent-color)"
              >{{ subtitle }}</span
            >
            <span v-if="emotion" class="h-[0.9em] w-px shrink-0 bg-white/15"></span>
            <span
              v-if="emotion"
              class="truncate text-[calc(11px*var(--pet-ui-scale,1))] font-medium text-[#ff8ce0]"
              >{{ emotion }}</span
            >
          </div>
          <div class="mx-[calc(13px*var(--pet-ui-scale,1))] h-px shrink-0 bg-white/10"></div>

          <!-- 下栏：台词打字机 / 输入框，发送键贴右下角（说话时隐藏） -->
          <div
            class="relative flex-1 px-[calc(13px*var(--pet-ui-scale,1))] pt-[calc(8px*var(--pet-ui-scale,1))] pb-[calc(10px*var(--pet-ui-scale,1))]"
          >
            <div
              v-show="speaking"
              ref="textRef"
              class="dialog-text-lock pet-dialog-scroll overflow-y-auto text-[calc(15px*var(--pet-ui-scale,1))] leading-[1.55] font-normal break-all whitespace-pre-line text-white [text-shadow:0_1px_2px_rgba(0,0,0,0.5)]"
              :style="{ maxHeight: `${maxHeight}px` }"
            ></div>
            <textarea
              v-show="!speaking"
              ref="textareaRef"
              v-model="messageText"
              rows="1"
              :placeholder="placeholderText"
              :readonly="!isInputEnabled"
              class="w-full resize-none border-none bg-transparent pr-[calc(40px*var(--pet-ui-scale,1))] leading-[1.55] font-normal text-white outline-none placeholder:text-white/45 placeholder:shadow-none [&::-webkit-scrollbar]:hidden"
              :style="{ fontSize: 'calc(15px * var(--pet-ui-scale, 1))', maxHeight: '3.4em' }"
              @keydown.enter.exact.prevent="send"
              @compositionstart="isComposing = true"
              @compositionend="isComposing = false"
            ></textarea>
            <button
              v-if="!speaking"
              type="button"
              class="absolute right-[calc(7px*var(--pet-ui-scale,1))] bottom-[calc(7px*var(--pet-ui-scale,1))] flex size-[calc(26px*var(--pet-ui-scale,1))] cursor-pointer items-center justify-center rounded-full border-0 bg-white/10 text-white/85 shadow-[inset_0_0_0_1px_rgba(255,255,255,0.12)] transition-[background-color,transform,color] hover:bg-white/20 hover:text-white active:scale-90 disabled:cursor-default disabled:opacity-35 disabled:hover:bg-white/10"
              :title="isSending ? t('game.dialog.stop') : undefined"
              :disabled="!isInputEnabled && !isSending"
              @click.stop="isSending ? stop() : send()"
            >
              <Square v-if="isSending" :size="12" fill="currentColor" />
              <SendHorizontal v-else :size="15" />
            </button>
          </div>
        </div>
      </div>
    </Transition>

    <div class="mt-1 w-full" :style="{ maxHeight: 'var(--notify-h)' }">
      <PetNotification />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PET_SEND_EVENT } from "@/components/pet/petMirror";
import { useGameStore } from "@/stores/modules/game";
import { useSettingsStore } from "@/stores/modules/settings";
import { useChatInput } from "@/composables/chat/useChatInput";
import { useDialogStatus } from "@/composables/chat/useDialogStatus";
import { useTypeWriter } from "@/composables/ui/useTypeWriter";
import { createCharRevealWriter } from "@/utils/typewriter/charReveal";
import { charRevealCharHtml } from "@/utils/typewriter/charHtml";
import {
  CHAT_BAND_GAP_BASE,
  CHAT_BOX_MIN_H_BASE,
  CHAT_INSET_BASE,
  CHAT_RADIUS_BASE,
} from "./constants";
import PetNotification from "./PetNotification.vue";
import { SendHorizontal, Square } from "@lucide/vue";

const props = defineProps<{
  visible: boolean;
  speaking: boolean;
  line: string;
  /** 台词序号，由主窗口随镜像发下；drained 时原样回传，用于区分是哪一句 */
  lineId: number;
  title?: string;
  subtitle?: string;
  emotion?: string;
  speed?: number;
  instant?: boolean;
  maxHeight: number;
}>();

const emit = defineEmits<{ advance: []; drained: [lineId: number] }>();

const { t } = useI18n();
const gameStore = useGameStore();
const settingsStore = useSettingsStore();

const scale = computed(() => settingsStore.pet?.scale || 1);
const px = (base: number) => `${Math.round(base * scale.value)}px`;
const BOX_MIN_H = CHAT_BOX_MIN_H_BASE;
const BOX_RADIUS = CHAT_RADIUS_BASE;
const BOX_GAP = CHAT_BAND_GAP_BASE;
const CHAT_INSET = CHAT_INSET_BASE;

const playerName = computed(() => gameStore.userName);
// 顶栏身份统一取镜像：说话态是台词的说话人，输入态主窗口已把身份切成玩家真名
const displayName = computed(() => props.title?.trim() || playerName.value);

const boxEl = ref<HTMLDivElement | null>(null);
// 点击穿透的命中区要贴着可见面板上报，而不是整条预留带
const getBoxRect = () => boxEl.value?.getBoundingClientRect() ?? null;

// --- 输入接线：与主界面 GameDialog 共用同一实现，发送桥接回主窗口 ---
const {
  text: messageText,
  isComposing,
  isSending,
  send,
  stop,
} = useChatInput({
  noModelTitleKey: "views.pet.chatInput.noModelTitle",
  noModelMessageKey: "views.pet.chatInput.noModelMessage",
  remoteSend: (text, screenshotBase64) => {
    void getCurrentWindow().emitTo("main", PET_SEND_EVENT, { text, screenshotBase64 });
  },
});

const { placeholderState, isInputEnabled } = useDialogStatus();

const placeholderText = computed(() => {
  const s = placeholderState.value;
  switch (s.kind) {
    case "hint":
      return s.hint || t("views.pet.chatInput.placeholder");
    case "thinking":
      return s.length > 0
        ? t("views.pet.chatInput.deepThought", { message: s.message, length: s.length })
        : s.message;
    case "waiting":
      return t("views.pet.chatInput.waiting");
    case "responding":
      return t("views.pet.chatInput.chatting");
    case "presenting":
      return "";
    default:
      return t("views.pet.chatInput.placeholderDefault");
  }
});

const textareaRef = ref<HTMLTextAreaElement | null>(null);

// 自动增高：隐藏时 scrollHeight 为 0，量了会把 textarea 钉成 0 高，
// 所以只在可见时测量，且每次从隐藏切回可见补量一次
const grow = () => {
  const el = textareaRef.value;
  if (!el || el.offsetParent === null) return;
  el.style.height = "auto";
  el.style.height = `${el.scrollHeight}px`;
};

watch([messageText, scale, () => props.speaking, () => props.visible], () => nextTick(grow), {
  flush: "post",
});

// --- 台词打字机 ---
const textRef = ref<HTMLElement | null>(null);

const charReveal = createCharRevealWriter({ charHtml: charRevealCharHtml });

// 正文超出上限时贴底跟随，否则最新字符一直在折叠区外；用户手动上翻就不再拽回去
const followBottom = (el: HTMLElement) => {
  if (el.scrollHeight - el.scrollTop - el.clientHeight < 24) el.scrollTop = el.scrollHeight;
};

const { startTyping, stopTyping, finishTyping, isTyping } = useTypeWriter(
  textRef,
  undefined,
  (el, text) => {
    charReveal.writeFn(el, text);
    followBottom(el);
  },
);

const displayEmpty = ref(true);
const shownLine = ref<string | null>(null);

let renderToken = 0;

// 按外框宽量、滚动条槽照常保留：克隆的换行宽度才与真实正文区逐字相同，
// 否则量出的高度会少一行，正文末尾被裁。克隆体直接铺字符 HTML，不借 charReveal：
// 用它会改动打字机正在依赖的增量状态
const measureLineHeight = (el: HTMLElement, line: string) => {
  const clone = el.cloneNode(false) as HTMLDivElement;
  clone.style.cssText = `position:fixed;left:-9999px;top:0;visibility:hidden;height:auto;overflow-y:scroll;width:${el.offsetWidth}px`;
  let html = "";
  for (let i = 0; i < line.length; i++) html += charRevealCharHtml(line.charAt(i), i, line, false);
  clone.innerHTML = html;
  el.parentElement?.appendChild(clone);
  const measured = clone.offsetHeight;
  clone.remove();
  return measured;
};

// 面板由 v-show 控制，而本组件的 post watcher 比 v-show 的 updated 钩子先跑：
// 两者同排进 post 回调队列且排序键相同，按入队顺序执行，watcher 在改 display 之前就被调起。
// 于是「隐藏 → 显示」那一句量到的宽高全是 0，据此写死高度会把正文整段裁没
// （表现为首句只有名字和情绪、对话框里却没有台词）。等一次 nextTick 再补量：
// 那时 DOM 已经上屏，而浏览器还没绘制，不会有可见的中间态。
const applyTextHeight = (el: HTMLElement, line: string, token: number) => {
  if (line.trim() === "") {
    el.style.height = "0px";
    return;
  }
  if (el.offsetWidth) {
    el.style.height = `${Math.min(measureLineHeight(el, line), props.maxHeight)}px`;
    return;
  }
  void nextTick().then(() => {
    if (token !== renderToken || textRef.value !== el || !el.offsetWidth) return;
    const measured = measureLineHeight(el, line);
    if (!measured) return;
    el.style.height = `${Math.min(measured, props.maxHeight)}px`;
    followBottom(el);
  });
};

const clearDisplay = () => {
  stopTyping();
  if (textRef.value) {
    textRef.value.innerHTML = "";
    textRef.value.style.height = "0px";
  }
  charReveal.reset();
  displayEmpty.value = true;
  shownLine.value = null;
};

const render = async (line: string, instant: boolean) => {
  const token = ++renderToken;
  // 和 token 一起捕获：完成信号必须属于本次渲染的那一句，emit 时再读 props.lineId 会串号
  const id = props.lineId;

  stopTyping();
  // 不清零高度：清零会让面板每句开头先塌回最小高再涨回来，
  // 涨的过程中贴底跟随会把整段文字往上推，看起来就是抖动
  if (textRef.value) {
    textRef.value.innerHTML = "";
    applyTextHeight(textRef.value, line, token);
  }
  charReveal.reset();

  if (instant) {
    if (textRef.value) {
      charReveal.renderInstant(textRef.value, line);
      followBottom(textRef.value);
    }
    displayEmpty.value = false;
    shownLine.value = line;
    emit("drained", id);
    return;
  }

  await startTyping(line, props.speed);
  if (token !== renderToken) return;
  displayEmpty.value = false;
  shownLine.value = line;
  // 自然打完或被 finishTyping 补全（TypeWriter.finish 会收口 start 的 promise）；过期渲染已被 token 挡掉
  if (!isTyping.value) emit("drained", id);
};

watch(
  () => [props.speaking, props.line, props.instant] as const,
  ([speaking, line, instant], prev) => {
    // 台词清空才丢弃显示内容；drained 只代表「这一句完整显示过」，
    // 切去输入态不是结束，更不能上报——否则会被当成能推进的信号
    if (!line) {
      renderToken++;
      clearDisplay();
      return;
    }
    if (!speaking) return;

    const sameLine = shownLine.value === line;
    const stillShown = prev?.[0] === true && !displayEmpty.value;
    if (stillShown && sameLine) return;

    const restoring = prev?.[0] === false && sameLine;
    void render(line, instant || restoring);
  },
  { immediate: true, flush: "post" },
);

const focusInput = () => {
  void nextTick(() => textareaRef.value?.focus());
};

defineExpose({ isTyping, finishTyping, focusInput, getBoxRect });
</script>

<style scoped>
/* 面板底色：基色平铺，上下不再有明暗差；浓度由桌宠设置的背景透明度驱动，
   缺省 0.84（桌宠窗是透明置顶窗，backdrop-filter 采不到桌面，靠底色不透明度压住背景）。
   顶部高光与内描边取主题色，深靛基色不变 */
.pet-chat-bg {
  --panel-alpha: var(--pet-panel-alpha, 0.84);
  background:
    linear-gradient(
      180deg,
      color-mix(in srgb, var(--accent-color) 9%, transparent),
      transparent 62%
    ),
    rgba(15, 28, 51, var(--panel-alpha));
  box-shadow:
    inset 0 1px 0 rgba(255, 255, 255, 0.1),
    inset 0 0 0 1px color-mix(in srgb, var(--accent-color) 28%, transparent);
}

/* 投影跟随面板圆角轮廓；变换锚点定在上沿，也就是头像底部 */
.pet-chat-box {
  transform-origin: top center;
  filter: drop-shadow(0 6px 16px rgba(3, 8, 18, 0.45));
}

/* 出入场：进场自头像底边向下展开，离场向上收回；预留带常驻，显隐不改窗口高度 */
.chat-box-enter-active {
  transition:
    opacity 0.2s cubic-bezier(0.16, 1, 0.3, 1),
    transform 0.26s cubic-bezier(0.16, 1, 0.3, 1);
}

.chat-box-leave-active {
  transition:
    opacity 0.13s ease-in,
    transform 0.16s cubic-bezier(0.55, 0, 1, 0.45);
}

.chat-box-enter-from,
.chat-box-leave-to {
  opacity: 0;
  transform: translateY(calc(-6px * var(--pet-ui-scale, 1))) scaleY(0.84);
}

/* 超长台词右侧细滚动条。槽位常驻：滚动条出现时正文宽度不变，逐字追加才不会整段重排。
   底部垫 0.4em 接住单字符的下浮起点，避免它在滚动区里来回撑高 */
.pet-dialog-scroll {
  scrollbar-gutter: stable;
  padding-bottom: 0.4em;
  scrollbar-width: thin;
  scrollbar-color: color-mix(in srgb, var(--accent-color) 45%, transparent) transparent;
}
.pet-dialog-scroll::-webkit-scrollbar {
  width: 4px;
}
.pet-dialog-scroll::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: color-mix(in srgb, var(--accent-color) 45%, transparent);
}
.pet-dialog-scroll::-webkit-scrollbar-track {
  background: transparent;
}

.dialog-text-lock {
  transition: height 0.25s cubic-bezier(0.25, 0.46, 0.45, 0.94);
}
</style>
