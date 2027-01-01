<template>
  <!-- 侧栏：竖排图标导航，悬停时在右侧提示页面名 -->
  <div
    v-if="placement === 'left'"
    class="glass-stage relative flex h-full w-16 flex-col items-center border-e border-(--rule) bg-white/[0.03] ps-(--safe-area-inset-left) pt-[calc(1rem+var(--safe-area-inset-top))] pb-[calc(1rem+var(--safe-area-inset-bottom))] text-(--ink)"
  >
    <img src="@/assets/images/LingChatLogo.webp" alt="Logo" class="w-12 shrink-0" />
    <nav
      ref="navContainer"
      class="relative mt-4 flex min-h-0 w-full flex-1 [scrollbar-width:none] flex-col items-center [justify-content:safe_center] gap-1.5 overflow-x-hidden overflow-y-auto"
      @scroll="hint = null"
    >
      <span
        ref="indicator"
        class="bg-brand absolute top-0 left-0 h-0 w-[3px] rounded-e-full shadow-[0_0_10px_var(--accent-color)]"
      />
      <button
        v-for="tab in TABS"
        :key="tab.id"
        :ref="(el) => setTabEl(tab.id, el)"
        type="button"
        class="grid size-11 shrink-0 place-items-center rounded-xl transition-colors"
        :class="
          uiStore.currentSettingsTab === tab.id
            ? 'bg-white/10 text-(--stage-accent)'
            : 'text-white/65 hover:bg-white/10 hover:text-white'
        "
        :aria-label="$t(tab.label)"
        :aria-current="uiStore.currentSettingsTab === tab.id ? 'page' : undefined"
        @click="switchTab(tab.id)"
        @mouseenter="showHint(tab.label, $event)"
        @mouseleave="hint = null"
      >
        <Icon :icon="tab.icon" :size="20" class="[&>svg]:size-full" />
      </button>
    </nav>
    <button
      type="button"
      class="stage-icon-btn mt-3 size-10 transition-transform duration-300 hover:rotate-90"
      :aria-label="$t('common.close')"
      @click="closeSettings"
    >
      <Icon icon="close" :size="22" class="[&>svg]:size-full" />
    </button>

    <span
      v-if="hint"
      class="pointer-events-none absolute left-full z-20 ms-2 -translate-y-1/2 rounded-md border border-(--rule) bg-(--note) px-2.5 py-1 text-xs whitespace-nowrap shadow-lg"
      :style="{ top: `${hint.pos}px` }"
    >
      {{ $t(hint.label) }}
    </span>
  </div>

  <!-- 顶栏：桌面端紧凑横排，文字放不下时只留图标并悬停提示 -->
  <div
    v-else-if="isGlassTop"
    class="glass-stage pt-safe relative flex h-[calc(3.5rem+var(--safe-area-inset-top))] w-full items-center gap-4 border-b border-(--rule) bg-white/[0.03] px-5 text-(--ink)"
  >
    <img src="@/assets/images/LingChatLogo.webp" alt="Logo" class="w-16 shrink-0" />
    <nav
      ref="navContainer"
      class="relative flex min-w-0 flex-1 [scrollbar-width:none] items-center [justify-content:safe_center] gap-1 self-stretch overflow-x-auto overflow-y-hidden"
      @scroll="hint = null"
    >
      <span
        ref="indicator"
        class="bg-brand absolute bottom-0 left-0 h-[2px] w-0 rounded-full shadow-[0_0_8px_var(--accent-color)]"
      />
      <button
        v-for="tab in TABS"
        :key="tab.id"
        :ref="(el) => setTabEl(tab.id, el)"
        type="button"
        class="flex h-9 shrink-0 items-center gap-2 rounded-lg px-3 text-sm transition-colors"
        :class="
          uiStore.currentSettingsTab === tab.id
            ? 'bg-white/10 font-semibold text-(--stage-accent)'
            : 'text-white/65 hover:bg-white/10 hover:text-white'
        "
        :aria-label="$t(tab.label)"
        :aria-current="uiStore.currentSettingsTab === tab.id ? 'page' : undefined"
        @click="switchTab(tab.id)"
        @mouseenter="showHint(tab.label, $event)"
        @mouseleave="hint = null"
      >
        <Icon :icon="tab.icon" :size="17" class="[&>svg]:size-full" />
        <span data-label class="hidden whitespace-nowrap lg:inline">{{ $t(tab.label) }}</span>
      </button>
    </nav>
    <button
      type="button"
      class="stage-icon-btn size-9 transition-transform duration-300 hover:rotate-90"
      :aria-label="$t('common.close')"
      @click="closeSettings"
    >
      <Icon icon="close" :size="20" class="[&>svg]:size-full" />
    </button>

    <span
      v-if="hint"
      class="pointer-events-none absolute top-full z-20 mt-1.5 -translate-x-1/2 rounded-md border border-(--rule) bg-(--note) px-2.5 py-1 text-xs whitespace-nowrap shadow-lg"
      :style="{ left: `${hint.pos}px` }"
    >
      {{ $t(hint.label) }}
    </span>
  </div>

  <!-- 横栏：小屏顶部或底部 -->
  <div
    v-else
    class="relative flex h-full w-full items-center justify-between px-5"
    :class="navPaddingClass"
  >
    <img src="@/assets/images/LingChatLogo.webp" alt="Logo" class="ml-5 hidden w-20 xl:block" />
    <nav
      ref="navContainer"
      class="custom-scroll relative flex h-full w-full flex-nowrap items-center justify-start gap-1 overflow-x-auto overflow-y-hidden px-2 duration-100 ease-in-out xl:[justify-content:safe_center]"
    >
      <div
        ref="indicator"
        class="bg-brand absolute bottom-[3px] left-0 z-10 h-1 w-0 rounded shadow-[0_0_10px_rgba(121,217,255,0.4)]"
      ></div>
      <Button
        v-for="tab in TABS"
        :key="tab.id"
        :ref="(el) => setTabEl(tab.id, el)"
        type="nav"
        class="shrink-0"
        :icon="tab.icon"
        :class="{ active: uiStore.currentSettingsTab === tab.id }"
        @click="switchTab(tab.id)"
      >
        <p class="hidden whitespace-nowrap xl:block">{{ $t(tab.label) }}</p>
      </Button>
    </nav>
    <Icon
      icon="close"
      class="hover:text-accent flex cursor-pointer items-center justify-center rounded-full border-none bg-transparent p-1.5 text-white transition-all duration-300 ease-in-out hover:rotate-90 hover:bg-white/10"
      :size="40"
      @click="closeSettings"
    ></Icon>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch, type ComponentPublicInstance } from "vue";
import { useUIStore } from "../../stores/modules/ui/ui";
import { useGameStore } from "../../stores/modules/game";
import { isMobile } from "../../utils/platform";
import { Button } from "../base";
import Icon, { type IconType } from "../base/widget/Icon.vue";

const props = defineProps<{
  /** 导航栏所在位置：left 为桌面端侧栏，top 在桌面端为紧凑顶栏、小屏为横栏，bottom 为横栏 */
  placement?: "left" | "top" | "bottom";
}>();

/** 剧本模式下临时隐藏的设置分区：只保留通用/历史/存档/日志/高级设置，恢复时删掉本集合与下方 filter */
const HIDDEN_SETTINGS_TABS: ReadonlySet<string> = new Set([
  "character",
  "achievement",
  "background",
  "sound",
  "plugins",
  "workshop",
]);

const gameStore = useGameStore();

/** 标签顺序须与 SettingsPanel 的滑动切换顺序一致；剧本模式下临时隐藏部分分区 */
const TABS = computed<{ id: string; icon: IconType; label: string }[]>(() =>
  (
    [
      { id: "character", icon: "character", label: "nav.character" },
      { id: "achievement", icon: "achievement", label: "nav.achievement" },
      { id: "text", icon: "text", label: "nav.text" },
      { id: "background", icon: "background", label: "nav.background" },
      { id: "sound", icon: "sound", label: "nav.sound" },
      { id: "history", icon: "history", label: "nav.history" },
      { id: "save", icon: "save", label: "nav.save" },
      { id: "advance", icon: "advance", label: "nav.advance" },
      { id: "log", icon: "log", label: "nav.log" },
      { id: "plugins", icon: "package", label: "nav.plugins" },
      { id: "workshop", icon: "cloud", label: "settings.workshop.title" },
    ] as const
  ).filter((tab) => !(gameStore.runningScript && HIDDEN_SETTINGS_TABS.has(tab.id))),
);

const uiStore = useUIStore();
const isRail = computed(() => props.placement === "left");
const isGlassTop = computed(() => props.placement === "top" && !uiStore.isSmallScreen);

const navPaddingClass = computed(() =>
  isMobile() ? (props.placement === "bottom" ? "pt-2 pb-safe" : "pt-safe pb-2") : "py-2",
);

const indicator = ref<HTMLElement | null>(null);
const navContainer = ref<HTMLElement | null>(null);

const tabEls: Record<string, HTMLElement> = {};
const setTabEl = (id: string, el: Element | ComponentPublicInstance | null) => {
  const node = el && "$el" in el ? el.$el : el;
  if (node instanceof HTMLElement) tabEls[id] = node;
  else delete tabEls[id];
};

/** 悬停提示，pos 为相对导航根节点的坐标：侧栏取纵向，顶栏取横向且仅在文字被隐藏时显示 */
const hint = ref<{ label: string; pos: number } | null>(null);
const showHint = (label: string, e: MouseEvent) => {
  const btn = e.currentTarget as HTMLElement;
  const nav = navContainer.value;
  if (!nav) return;
  if (isRail.value) {
    hint.value = {
      label,
      pos: nav.offsetTop + btn.offsetTop - nav.scrollTop + btn.offsetHeight / 2,
    };
  } else if (btn.querySelector<HTMLElement>("[data-label]")?.offsetParent === null) {
    hint.value = {
      label,
      pos: nav.offsetLeft + btn.offsetLeft - nav.scrollLeft + btn.offsetWidth / 2,
    };
  }
};

// 侧栏指示条贴左缘竖向移动，顶栏与横栏指示条贴底边横向移动
const moveIndicator = (target: HTMLElement) => {
  const bar = indicator.value;
  if (!bar) return;
  if (isRail.value) {
    bar.style.top = `${target.offsetTop + target.offsetHeight * 0.2}px`;
    bar.style.height = `${target.offsetHeight * 0.6}px`;
  } else if (isGlassTop.value) {
    bar.style.left = `${target.offsetLeft + target.offsetWidth * 0.15}px`;
    bar.style.width = `${target.offsetWidth * 0.7}px`;
  } else {
    bar.style.left = `${target.offsetLeft}px`;
    bar.style.width = `${target.offsetWidth}px`;
  }
};

let transitionTimer: number | null = null;
const switchTab = (tabName: string) => {
  uiStore.setSettingsTab(tabName);
  const bar = indicator.value;
  if (!bar) return;
  const ease = "0.3s cubic-bezier(0.18, 0.89, 0.32, 1)";
  bar.style.transition = `left ${ease}, width ${ease}, top ${ease}, height ${ease}`;
  // 动画结束后撤掉过渡，避免尺寸变化重定位时也带动画
  if (transitionTimer !== null) clearTimeout(transitionTimer);
  transitionTimer = window.setTimeout(() => {
    transitionTimer = null;
    if (indicator.value) indicator.value.style.transition = "unset";
  }, 400);
};

// 定位指示条并把激活项滚回可视区
const initIndicator = () => {
  const btn = tabEls[uiStore.currentSettingsTab];
  const nav = navContainer.value;
  if (!btn || !nav) return;
  moveIndicator(btn);
  // 不能用 scrollIntoView：transform 缩放下 body 可滚动，会连带把 fixed 的设置面板滚出视口，只滚动 nav 自身
  if (isRail.value) {
    nav.scrollTo({
      top: btn.offsetTop - nav.clientHeight / 2 + btn.clientHeight / 2,
      behavior: "smooth",
    });
  } else {
    nav.scrollTo({
      left: btn.offsetLeft - nav.clientWidth / 2 + btn.clientWidth / 2,
      behavior: "smooth",
    });
  }
};

// 切换导航形态时 nav 元素会重建，跟着重新监听尺寸
const resizeObserver = new ResizeObserver(() => initIndicator());
watch(
  navContainer,
  (el, old) => {
    if (old) resizeObserver.unobserve(old);
    if (el) resizeObserver.observe(el);
  },
  { flush: "post" },
);
onUnmounted(() => {
  resizeObserver.disconnect();
  if (transitionTimer !== null) clearTimeout(transitionTimer);
});

watch(
  () => uiStore.currentSettingsTab,
  () => nextTick(initIndicator),
);

const closeSettings = () => {
  hint.value = null;
  uiStore.toggleSettings(false);
};
</script>

<style lang="css" scoped>
/* 原写法 ".custom-scroll ::-webkit-scrollbar" 中间的空格使其匹配后代元素，
     从未作用于 nav 自身，横向滚动条一直回退到全局 8px 样式（issue #707 图 30） */
.custom-scroll::-webkit-scrollbar {
  width: 8px;
  height: 2px;
}

.custom-scroll::-webkit-scrollbar-track {
  background: transparent;
}

.custom-scroll::-webkit-scrollbar-thumb {
  background: var(--accent-color);
  border-radius: 2px;
}
</style>
