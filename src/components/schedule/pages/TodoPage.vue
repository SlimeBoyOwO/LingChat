<template>
  <div v-if="uiStore.scheduleView === 'todo_groups'" class="space-y-8">
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <div
        v-for="(group, id) in todoGroups"
        :key="'group-' + id"
        class="group stage-card stage-card-link flex items-center gap-3 py-3 ps-4 pe-2"
        @click="selectTodoGroup(id)"
      >
        <span
          class="grid size-9 shrink-0 place-items-center rounded-full border border-(--binding)/50 text-(--binding)"
        >
          <Folder :size="17" :stroke-width="1.6" />
        </span>
        <div class="min-w-0 flex-1">
          <h4 class="truncate font-semibold">{{ group.title }}</h4>
          <p class="text-xs text-(--muted) tabular-nums">
            {{ $t("ui.todoPage.taskCount", { count: group.todos.length }) }}
          </p>
        </div>
        <button
          type="button"
          class="stage-icon-btn opacity-0 group-hover:opacity-100 hover:text-red-300 focus-visible:opacity-100"
          :aria-label="$t('common.delete')"
          @click.stop="removeTodoGroup(id)"
        >
          <Trash2 :size="15" />
        </button>
        <ChevronRight :size="17" class="shrink-0 text-(--muted) group-hover:text-(--ink)" />
      </div>
    </div>

    <section class="space-y-2">
      <h3 class="flex items-center gap-2 text-xs font-semibold tracking-[0.2em] text-(--muted)">
        <Zap :size="13" class="text-(--earned)" />
        {{ $t("ui.todoPage.globalPending") }}
      </h3>
      <p
        v-if="globalPendingTodos.length === 0"
        class="rounded-xl border border-dashed border-(--rule) py-10 text-center text-sm text-(--muted)"
      >
        {{ $t("ui.todoPage.noPending") }}
      </p>
      <div
        v-for="todo in globalPendingTodos"
        :key="'global-' + todo.id"
        class="stage-card stage-card-link flex items-start gap-3 px-4 py-3"
        @click="openEdit(todo)"
      >
        <button
          type="button"
          :class="[checkClass, 'border-(--muted) hover:border-(--stage-accent)']"
          :aria-label="todo.text"
          @click.stop="completeTodo(todo)"
        ></button>
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span :class="tagClass">{{ todo.groupTitle }}</span>
            <p class="font-medium break-words">{{ todo.text }}</p>
          </div>
          <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
            <span class="flex" :aria-label="String(todo.priority)">
              <Star
                v-for="n in 5"
                :key="n"
                :size="11"
                :class="n <= todo.priority ? 'fill-current text-(--earned)' : 'text-(--rule)'"
              />
            </span>
            <span
              v-if="todo.deadline"
              class="flex items-center gap-1"
              :class="isOverdue(todo) ? 'text-red-300' : 'text-(--binding)'"
            >
              <CalendarClock :size="12" />
              {{ formatDeadline(todo.deadline) }}
              <BellRing v-if="todo.remindBeforeMinutes" :size="12" />
            </span>
          </div>
        </div>
      </div>
    </section>

    <section v-if="globalCompletedTodos.length > 0" class="space-y-2">
      <button
        type="button"
        class="flex items-center gap-1.5 text-xs text-(--muted) hover:text-(--ink)"
        :aria-expanded="showCompleted"
        @click="showCompleted = !showCompleted"
      >
        <ChevronDown
          :size="15"
          class="transition-transform"
          :class="{ '-rotate-90': !showCompleted }"
        />
        {{ $t("ui.todoPage.completedHistory", { count: globalCompletedTodos.length }) }}
      </button>
      <div v-if="showCompleted">
        <div
          v-for="todo in globalCompletedTodos"
          :key="'done-' + todo.id"
          class="flex items-center gap-3 border-b border-(--rule) px-1 py-2.5 last:border-b-0"
        >
          <CheckCircle :size="17" class="shrink-0 text-(--earned)" />
          <span :class="tagClass">{{ todo.groupTitle }}</span>
          <p class="min-w-0 flex-1 truncate text-sm text-(--muted) line-through">
            {{ todo.text }}
          </p>
          <button
            type="button"
            class="shrink-0 text-xs text-(--binding) hover:underline"
            @click.stop="undoComplete(todo)"
          >
            {{ $t("ui.todoPage.undo") }}
          </button>
        </div>
      </div>
    </section>
  </div>

  <div v-if="uiStore.scheduleView === 'todo_detail'" class="mx-auto max-w-2xl">
    <div
      v-if="activeTodoGroup.todos.length === 0"
      class="flex flex-col items-center gap-3 py-20 text-sm text-(--muted)"
    >
      <Inbox :size="32" :stroke-width="1.4" />
      <p>{{ $t("ui.todoPage.emptyDetail") }}</p>
    </div>
    <div
      v-for="(todo, idx) in activeTodoGroup.todos"
      :key="'detail-todo-' + todo.id"
      class="group flex cursor-pointer items-start gap-3 border-b border-(--rule) px-1 py-3.5 last:border-b-0"
      @click="openEdit(todo)"
    >
      <button
        type="button"
        :class="[
          checkClass,
          todo.completed
            ? 'border-(--earned) bg-(--earned) text-(--on-seal)'
            : 'border-(--muted) hover:border-(--stage-accent)',
        ]"
        :aria-label="todo.text"
        :aria-pressed="todo.completed"
        @click.stop="todo.completed ? undoComplete(todo) : completeTodo(todo)"
      >
        <Check v-if="todo.completed" :size="13" :stroke-width="3" />
      </button>
      <div class="min-w-0 flex-1" :class="{ 'opacity-55': todo.completed }">
        <p
          class="font-medium break-words group-hover:text-(--stage-accent)"
          :class="{ 'line-through': todo.completed }"
        >
          {{ todo.text }}
        </p>
        <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
          <span class="flex" :aria-label="String(todo.priority)">
            <Star
              v-for="n in 5"
              :key="n"
              :size="11"
              :class="n <= todo.priority ? 'fill-current text-(--earned)' : 'text-(--rule)'"
            />
          </span>
          <span
            v-if="todo.deadline"
            class="flex items-center gap-1"
            :class="isOverdue(todo) ? 'text-red-300' : 'text-(--binding)'"
          >
            <CalendarClock :size="12" />
            {{ formatDeadline(todo.deadline) }}
            <BellRing v-if="todo.remindBeforeMinutes" :size="12" />
          </span>
        </div>
      </div>
      <button
        type="button"
        class="stage-icon-btn hover:text-red-300"
        :aria-label="$t('common.delete')"
        @click.stop="removeItem(idx)"
      >
        <Trash2 :size="16" />
      </button>
    </div>
  </div>

  <BaseModal
    :show="showModal"
    :title="modalTitle"
    theme="stage"
    @close="showModal = false"
    @confirm="confirmCreate"
  >
    <!-- 场景1：新建待办分组 -->
    <template v-if="modalMode === 'group'">
      <input
        v-model="formData.groupTitle"
        :placeholder="$t('ui.todoPage.groupNamePlaceholder')"
        class="stage-field"
      />
    </template>

    <!-- 场景2：新建具体任务 -->
    <template v-else>
      <input
        v-model="formData.todoText"
        :placeholder="$t('ui.todoPage.taskContentPlaceholder')"
        class="stage-field"
      />
      <div :class="fieldRow">
        <span class="ps-1.5 pe-1 text-xs text-(--muted)">{{
          $t("ui.todoPage.priorityLabel")
        }}</span>
        <button
          v-for="s in 5"
          :key="'prio-' + s"
          @click="formData.priority = s"
          type="button"
          class="transition-transform active:scale-125"
        >
          <Star
            :size="22"
            :class="s <= formData.priority ? 'fill-current text-(--earned)' : 'text-(--rule)'"
          />
        </button>
      </div>

      <!-- 截止时间（可选） -->
      <div :class="fieldRow">
        <CalendarClock :size="16" class="ms-1.5 shrink-0 text-(--muted)" />
        <input
          v-model="formData.deadline"
          type="datetime-local"
          class="min-w-0 flex-1 bg-transparent px-1 py-1.5 text-sm text-(--ink) outline-none"
        />
        <button
          v-if="formData.deadline"
          type="button"
          class="shrink-0 px-2 text-(--muted) hover:text-red-300"
          @click="formData.deadline = ''"
        >
          <X :size="16" />
        </button>
      </div>

      <!-- 提前提醒（可选，依赖截止时间） -->
      <div :class="fieldRow">
        <BellRing
          :size="16"
          class="ms-1.5 shrink-0"
          :class="formData.deadline ? 'text-(--muted)' : 'text-(--rule)'"
        />
        <select
          v-model="formData.remindBeforeMinutes"
          :disabled="!formData.deadline"
          class="stage-field min-w-0 flex-1 border-none bg-transparent px-1 py-1.5"
        >
          <option v-for="opt in reminderOptions" :key="String(opt.value)" :value="opt.value">
            {{ opt.label }}
          </option>
        </select>
      </div>
    </template>
  </BaseModal>
</template>

<script setup lang="ts">
import { ref, computed, reactive, watch, onMounted } from "vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import {
  Trash2,
  Star,
  Folder,
  ChevronRight,
  Zap,
  CheckCircle,
  ChevronDown,
  Inbox,
  Check,
  CalendarClock,
  BellRing,
  X,
} from "@lucide/vue";
import { getSchedules, saveSchedules } from "@/api/services/schedule";

import BaseModal from "@/components/ui/BaseModal.vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const uiStore = useUIStore();

const showCompleted = ref(false);
const todoInitialized = ref(false);
const preventFirstSave = ref(true);
const selectedTodoGroupId = ref<string | null>(null);

interface TodoItem {
  id: number;
  text: string;
  deadline?: string | null;
  /** 截止前多少分钟提醒；null / 缺省表示不提醒 */
  remindBeforeMinutes?: number | null;
  priority: number;
  completed: boolean;
}

interface TodoGroup {
  title: string;
  description?: string;
  todos: TodoItem[];
}

interface TodoItemWithGroup extends TodoItem {
  groupTitle: string;
  gid: string;
}

const todoGroups = ref<Record<string, TodoGroup>>({});

const loadData = async () => {
  try {
    const data = await getSchedules();
    if (data && data.todoGroups) {
      todoGroups.value = data.todoGroups;
    }
  } catch (e) {
    console.error("Failed to load todos", e);
  } finally {
    todoInitialized.value = true;
  }
};

watch(
  todoGroups,
  async (newVal) => {
    if (!todoInitialized.value) return;
    if (preventFirstSave.value) {
      preventFirstSave.value = false;
      return;
    }

    try {
      await saveSchedules({ todoGroups: newVal });
    } catch (e) {
      console.error("Failed to save todos", e);
    }
  },
  { deep: true },
);

onMounted(() => {
  loadData();
});

const activeTodoGroup = computed(() => {
  if (!selectedTodoGroupId.value) {
    return { todos: [] };
  }
  return todoGroups.value[selectedTodoGroupId.value] || { todos: [] };
});

const globalPendingTodos = computed(() => {
  const list: TodoItemWithGroup[] = [];
  Object.keys(todoGroups.value).forEach((gid) => {
    const group = todoGroups.value[gid];
    if (group) {
      group.todos.forEach((t) => {
        if (!t.completed)
          list.push({
            ...t,
            groupTitle: group.title,
            gid,
          });
      });
    }
  });
  return list.sort((a, b) => b.priority - a.priority);
});

const globalCompletedTodos = computed(() => {
  const list: TodoItemWithGroup[] = [];
  Object.keys(todoGroups.value).forEach((gid) => {
    const group = todoGroups.value[gid];
    if (group) {
      group.todos.forEach((t) => {
        if (t.completed)
          list.push({
            ...t,
            groupTitle: group.title,
            gid,
          });
      });
    }
  });
  return list;
});

// 修改 completeTodo
const completeTodo = (todo: TodoItem | TodoItemWithGroup) => {
  // 兼容两种情况：全局视图传来带有 gid 的 copy 对象，详情视图传来没有 gid 的原始对象
  const targetTodo = resolveOriginal(todo);
  if (targetTodo) {
    targetTodo.completed = true;
  }
};

// 修改 undoComplete
const undoComplete = (todo: TodoItem | TodoItemWithGroup) => {
  const targetTodo = resolveOriginal(todo);
  if (targetTodo) {
    targetTodo.completed = false;
  }
};

const removeItem = (idx: number) => {
  activeTodoGroup.value.todos.splice(idx, 1);
};

const removeTodoGroup = (id: string) => {
  delete todoGroups.value[id];
};

const selectTodoGroup = (id: string) => {
  selectedTodoGroupId.value = id;
  uiStore.scheduleView = "todo_detail";
};
const showModal = ref(false);
/** 弹窗场景。不能只看 scheduleView：分组总览页也能点开待办条目做编辑。 */
const modalMode = ref<"group" | "task">("task");
const editingId = ref<number | null>(null);
const editingGid = ref<string | null>(null);
const formData = reactive({
  groupTitle: "",
  todoText: "",
  priority: 1,
  /** datetime-local 的原生格式：YYYY-MM-DDTHH:mm，空串表示未设 */
  deadline: "",
  remindBeforeMinutes: null as number | null,
});

/** 弹窗内的玻璃态输入框样式，与日程面板的深色毛玻璃风格一致 */
const fieldRow =
  "flex items-center gap-2 rounded-lg border border-(--rule) bg-white/5 p-1.5 [color-scheme:dark]";
const checkClass =
  "mt-0.5 grid size-5 shrink-0 place-items-center rounded-md border-[1.5px] transition-colors";
const tagClass =
  "shrink-0 rounded-full border border-(--rule) px-2 py-px text-[11px] text-(--binding)";

const reminderOptions = computed(() => [
  { value: null as number | null, label: t("ui.todoPage.reminderOff") },
  { value: 5, label: t("ui.todoPage.reminderMinutes", { count: 5 }) },
  { value: 15, label: t("ui.todoPage.reminderMinutes", { count: 15 }) },
  { value: 30, label: t("ui.todoPage.reminderMinutes", { count: 30 }) },
  { value: 60, label: t("ui.todoPage.reminderHours", { count: 1 }) },
  { value: 1440, label: t("ui.todoPage.reminderDays", { count: 1 }) },
]);

/** 归一化为 datetime-local 能回显的格式，兼容 AI 写入的自由字符串 */
const toLocalInput = (raw?: string | null): string => {
  if (!raw) return "";
  const normalized = raw.trim().replace(" ", "T").slice(0, 16);
  return /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(normalized) ? normalized : "";
};

const formatDeadline = (raw?: string | null): string => {
  const local = toLocalInput(raw);
  return local ? local.slice(5).replace("T", " ") : "";
};

const isOverdue = (todo: TodoItem): boolean => {
  const local = toLocalInput(todo.deadline);
  if (!local || todo.completed) return false;
  return new Date(local).getTime() < Date.now();
};

/** 按 gid 还原原始条目对象（全局视图传来的是副本，详情视图是原始引用） */
const resolveOriginal = (
  todo: TodoItem | TodoItemWithGroup,
  gid?: string | null,
): TodoItem | undefined => {
  const targetGid = gid ?? (todo as TodoItemWithGroup).gid ?? selectedTodoGroupId.value;
  if (!targetGid) return undefined;
  return todoGroups.value[targetGid]?.todos.find((it) => it.id === todo.id);
};

const modalTitle = computed(() => {
  if (modalMode.value === "group") return t("ui.todoPage.newGroup");
  return editingId.value !== null ? t("ui.todoPage.editTask") : t("ui.todoPage.newTask");
});

const resetForm = () => {
  formData.groupTitle = "";
  formData.todoText = "";
  formData.priority = 1;
  formData.deadline = "";
  formData.remindBeforeMinutes = null;
  editingId.value = null;
  editingGid.value = null;
};

const handleCreate = () => {
  resetForm();
  modalMode.value = uiStore.scheduleView === "todo_groups" ? "group" : "task";
  showModal.value = true;
};

/** 打开编辑弹窗。gid 用于定位条目所属分组。 */
const openEdit = (todo: TodoItem | TodoItemWithGroup, gid?: string) => {
  resetForm();
  modalMode.value = "task";
  editingId.value = todo.id;
  editingGid.value = gid ?? (todo as TodoItemWithGroup).gid ?? selectedTodoGroupId.value;
  formData.todoText = todo.text;
  formData.priority = todo.priority;
  formData.deadline = toLocalInput(todo.deadline);
  formData.remindBeforeMinutes = todo.remindBeforeMinutes ?? null;
  showModal.value = true;
};

const confirmCreate = () => {
  if (modalMode.value === "group") {
    // 新建组
    const newId = "t" + Date.now();
    todoGroups.value[newId] = {
      title: formData.groupTitle,
      todos: [],
    };
  } else {
    const deadline = formData.deadline || null;
    // 没有截止时间的提醒没有意义
    const remindBeforeMinutes = deadline ? formData.remindBeforeMinutes : null;
    if (editingId.value !== null) {
      // 编辑已有任务
      const target = resolveOriginal({ id: editingId.value } as TodoItem, editingGid.value);
      if (target) {
        target.text = formData.todoText;
        target.priority = formData.priority;
        target.deadline = deadline;
        target.remindBeforeMinutes = remindBeforeMinutes;
      }
    } else if (selectedTodoGroupId.value) {
      // 新建任务
      const group = todoGroups.value[selectedTodoGroupId.value];
      if (group) {
        group.todos.push({
          id: Date.now(),
          text: formData.todoText,
          priority: formData.priority,
          completed: false,
          deadline,
          remindBeforeMinutes,
        });
      }
    }
  }
  showModal.value = false;
  resetForm();
};

defineExpose({ handleCreate });
</script>
