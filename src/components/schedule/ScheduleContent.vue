<template>
  <GlassSplit
    :pane="uiStore.isNarrowScreen ? (narrowViewLevel === 'menu' ? 'index' : 'main') : undefined"
    :title="titleInfo.title"
    :subtitle="titleInfo.subtitle"
  >
    <template #index>
      <h2 class="font-journal flex items-center gap-2 text-lg font-bold tracking-wide md:text-xl">
        <PawPrint
          :size="20"
          :stroke-width="1.7"
          class="shrink-0 -rotate-12 text-(--stage-accent)"
        />
        {{ $t("ui.schedulePanel.title") }}
      </h2>

      <nav
        class="mt-5 flex min-h-0 flex-col gap-0.5 border-t border-(--rule) pt-3"
        :aria-label="$t('ui.schedulePanel.title')"
      >
        <button
          v-for="item in navItems"
          :key="item.view"
          type="button"
          class="stage-nav-item"
          :aria-current="uiStore.scheduleView.startsWith(item.prefix) ? 'page' : undefined"
          @click="changeView(item.view)"
        >
          <component :is="item.icon" :size="16" class="shrink-0" />
          <span class="truncate">{{ $t(item.label) }}</span>
        </button>
      </nav>

      <div class="stage-card my-10 px-4 py-3.5">
        <Toggle :checked="widgetOpen" @change="toggleWidget">
          <span class="text-sm font-semibold text-(--ink)">{{
            $t("ui.scheduleContent.todoWidgetTitle")
          }}</span>
        </Toggle>
        <p class="mt-2 text-xs leading-relaxed text-(--muted)">
          {{ $t("ui.scheduleContent.todoWidgetTip") }}
        </p>
      </div>
    </template>

    <template #lead>
      <button
        v-if="uiStore.isNarrowScreen || isDetailView"
        type="button"
        class="stage-icon-btn -ms-1"
        :aria-label="$t('common.back')"
        @click="uiStore.isNarrowScreen && !isDetailView ? (narrowViewLevel = 'menu') : goBack()"
      >
        <ChevronLeft :size="20" />
      </button>
    </template>
    <template #actions>
      <button v-if="canCreate" type="button" class="stage-btn-primary" @click="triggerCreate">
        <Plus :size="16" />
        <span v-if="!uiStore.isNarrowScreen">{{ $t("ui.scheduleContent.create") }}</span>
      </button>
    </template>

    <SchedulePage ref="scheduleRef" />
    <TodoPage ref="todoRef" />
    <CalendarPage ref="calendarRef" />
    <ProactivePage />
    <ToolCallsPage />
  </GlassSplit>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useUIStore } from "@/stores/modules/ui/ui";
import TodoPage from "@/components/schedule/pages/TodoPage.vue";
import SchedulePage from "@/components/schedule/pages/SchedulePage.vue";
import CalendarPage from "@/components/schedule/pages/CalendarPage.vue";
import ProactivePage from "@/components/schedule/pages/ProactivePage.vue";
import ToolCallsPage from "@/components/schedule/pages/ToolCallsPage.vue";
import {
  Layers,
  CheckCircle2,
  CalendarDays,
  Plus,
  Cat,
  ChevronLeft,
  PawPrint,
  Wrench,
} from "@lucide/vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import Toggle from "@/components/base/widget/Toggle.vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import {
  TODO_WIDGET_STATE_EVENT,
  closeTodoWidget,
  isTodoWidgetOpen,
  openTodoWidget,
} from "@/utils/todoWidget";

const uiStore = useUIStore();
const { t } = useI18n();
const narrowViewLevel = ref<"menu" | "content">("menu");

const scheduleRef = ref();
const todoRef = ref();
const calendarRef = ref();

const navItems = [
  {
    view: "schedule_groups",
    prefix: "schedule",
    icon: Layers,
    label: "ui.scheduleContent.navSchedule",
  },
  { view: "todo_groups", prefix: "todo", icon: CheckCircle2, label: "ui.scheduleContent.navTodo" },
  {
    view: "calendar",
    prefix: "calendar",
    icon: CalendarDays,
    label: "ui.scheduleContent.navCalendar",
  },
  {
    view: "proactive_settings",
    prefix: "proactive",
    icon: Cat,
    label: "ui.scheduleContent.navProactive",
  },
  {
    view: "tool_calls",
    prefix: "tool_calls",
    icon: Wrench,
    label: "ui.scheduleContent.navToolCalls",
  },
];
const isDetailView = computed(
  () => uiStore.scheduleView === "schedule_detail" || uiStore.scheduleView === "todo_detail",
);
const canCreate = computed(
  () =>
    !uiStore.scheduleView.startsWith("proactive") && !uiStore.scheduleView.startsWith("tool_calls"),
);
const titleInfo = computed(() => {
  const currentView = uiStore.scheduleView;

  if (currentView.startsWith("schedule")) {
    return {
      title: t("ui.scheduleContent.titleSchedule"),
      subtitle: t("ui.scheduleContent.subtitleSchedule"),
    };
  } else if (currentView.startsWith("todo")) {
    return {
      title: t("ui.scheduleContent.titleTodo"),
      subtitle: t("ui.scheduleContent.subtitleTodo"),
    };
  } else if (currentView.startsWith("proactive")) {
    return {
      title: t("ui.scheduleContent.titleProactive"),
      subtitle: t("ui.scheduleContent.subtitleProactive"),
    };
  } else if (currentView.startsWith("tool_calls")) {
    return {
      title: t("ui.scheduleContent.titleToolCalls"),
      subtitle: t("ui.scheduleContent.subtitleToolCalls"),
    };
  } else if (currentView.startsWith("calendar")) {
    return {
      title: t("ui.scheduleContent.titleCalendar"),
      subtitle: t("ui.scheduleContent.subtitleCalendar"),
    };
  } else {
    // 默认情况
    return {
      title: t("ui.scheduleContent.titleDefault"),
      subtitle: t("ui.scheduleContent.subtitleDefault"),
    };
  }
});

const triggerCreate = () => {
  const currentView = uiStore.scheduleView;

  // 这里的逻辑是：判断当前在哪个视图，就调用哪个组件内部的 handleCreate 方法
  if (currentView.startsWith("schedule")) {
    // 日程相关视图
    scheduleRef.value?.handleCreate();
  } else if (currentView.startsWith("todo")) {
    // 待办相关视图
    todoRef.value?.handleCreate();
  } else if (currentView === "calendar") {
    // 日历视图
    calendarRef.value?.handleCreate();
  }
};

const changeView = (view: string) => {
  uiStore.scheduleView = view;
  // 窄屏下自动切换到内容视图
  if (uiStore.isNarrowScreen) {
    narrowViewLevel.value = "content";
  }
};

const goBack = () => {
  if (uiStore.scheduleView === "schedule_detail") {
    uiStore.scheduleView = "schedule_groups";
  } else if (uiStore.scheduleView === "todo_detail") {
    uiStore.scheduleView = "todo_groups";
  }
};

// ─── TODO 小组件开关 ────────────────────────────────────────
// 状态以「窗口是否真的开着」为准，而不是本地布尔值：小组件可以自己关掉自己
const widgetOpen = ref(false);
let unlistenWidgetState: UnlistenFn | null = null;

const syncWidgetState = async () => {
  widgetOpen.value = await isTodoWidgetOpen();
};

const toggleWidget = async (next: boolean) => {
  widgetOpen.value = next;
  if (next) {
    await openTodoWidget();
  } else {
    await closeTodoWidget();
  }
};

onMounted(async () => {
  await syncWidgetState();
  // 小组件自己关掉时会发这个事件；本组件未挂载期间漏掉的事件由上面的初始回读兜底
  unlistenWidgetState = await listen(TODO_WIDGET_STATE_EVENT, () => void syncWidgetState());
});

onUnmounted(() => {
  unlistenWidgetState?.();
});
</script>
