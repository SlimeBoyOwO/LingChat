<template>
  <div class="flex h-full w-full flex-col">
    <article class="flex h-full w-full flex-col">
      <header
        class="mb-3 flex shrink-0 flex-wrap items-center gap-2 border-b pb-2 transition-colors"
        :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-100'"
      >
        <div class="min-w-0">
          <div class="mb-0.5 flex items-center gap-2">
            <!-- 在详情页时提供返回按钮 -->
            <button
              v-if="activePage === 'todo_detail'"
              @click="activePage = 'todo_groups'"
              class="shrink-0 rounded-md p-1 transition-colors hover:bg-slate-500/20"
              :class="isDarkMode ? 'text-slate-300' : 'text-slate-600'"
              :title="$t('pet.todo.backToGroups')"
            >
              <ArrowLeft class="size-4" />
            </button>

            <h2
              class="truncate text-[15px] font-bold tracking-wide transition-colors"
              :class="isDarkMode ? 'text-slate-100' : 'text-slate-800'"
            >
              {{
                activePage === "todo_groups" ? $t("pet.todo.groupsTitle") : activeTodoGroup.title
              }}
            </h2>
          </div>
          <p
            class="text-xs leading-snug font-medium transition-colors"
            :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
          >
            {{
              activePage === "todo_groups" ? $t("pet.todo.groupsDesc") : $t("pet.todo.detailDesc")
            }}
          </p>
        </div>
        <button
          @click="handleCreate"
          class="ml-auto flex shrink-0 cursor-pointer items-center gap-1 rounded-lg border px-3 py-1.5 text-[12px] font-semibold transition-all active:scale-95"
          :class="
            isDarkMode
              ? 'border-(--accent-color)/35 bg-(--accent-color)/15 text-(--accent-color) hover:bg-(--accent-color)/25'
              : 'border-(--accent-color)/50 bg-(--accent-color)/12 text-(--accent-color) hover:bg-(--accent-color)/20'
          "
        >
          <Cross class="size-3.5" />
          <span>{{ $t("pet.todo.create") }}</span>
        </button>
      </header>

      <!-- 滚动内容区 -->
      <div class="flex-1 space-y-5 overflow-y-auto pr-1 pb-1">
        <!-- ================= 视图 1：任务分组总览 ================= -->
        <div v-if="activePage === 'todo_groups'" class="space-y-5">
          <div class="grid grid-cols-1 gap-2.5">
            <div
              v-for="(group, id) in todoGroups"
              :key="'group-' + id"
              @click="selectTodoGroup(id as string)"
              class="group relative flex cursor-pointer flex-col overflow-hidden rounded-xl border p-3.5 shadow-sm transition-colors duration-300"
              :class="
                isDarkMode
                  ? 'border-sky-400/20 bg-slate-900/40 hover:border-sky-400/60'
                  : 'border-sky-200/70 bg-white/55 hover:border-sky-300'
              "
            >
              <!-- 左侧强调线 -->
              <div
                class="absolute top-0 left-0 h-full w-[3px] transition-colors duration-300"
                :class="
                  isDarkMode
                    ? 'bg-sky-700 group-hover:bg-sky-400'
                    : 'bg-sky-300 group-hover:bg-sky-500'
                "
              ></div>

              <!-- 删除按钮 (悬浮显示) -->
              <button
                @click.stop="removeTodoGroup(id as string)"
                class="absolute top-2.5 right-2.5 rounded-md p-1 text-slate-400 opacity-0 transition-all group-hover:opacity-100 hover:bg-red-500/10 hover:text-red-500"
              >
                <Trash2 class="size-4" />
              </button>

              <div class="flex h-full flex-col gap-0.5 pl-2">
                <div class="flex items-center gap-1.5">
                  <Folder
                    class="size-3.5 transition-colors"
                    :class="isDarkMode ? 'text-sky-500' : 'text-sky-600'"
                  />
                  <span
                    class="font-mono text-[10px] font-bold tracking-wider uppercase"
                    :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
                  >
                    TODO GROUP
                  </span>
                </div>
                <h3
                  class="truncate pr-6 text-[13px] font-semibold transition-colors"
                  :class="isDarkMode ? 'text-slate-200' : 'text-slate-700'"
                >
                  {{ group.title }}
                </h3>
                <p
                  class="mt-auto text-[11px] leading-relaxed transition-colors"
                  :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
                >
                  {{ $t("pet.todo.taskCount", { count: group.todos.length }) }}
                </p>
              </div>
            </div>
          </div>

          <!-- 全局进行中任务列表 -->
          <div class="space-y-2">
            <div
              class="flex items-center gap-1.5 border-b pb-1.5"
              :class="isDarkMode ? 'border-sky-400/20' : 'border-sky-200/70'"
            >
              <Zap class="size-3.5 text-(--accent-color)" />
              <h3
                class="font-mono text-[10px] font-bold tracking-widest uppercase"
                :class="isDarkMode ? 'text-slate-300' : 'text-slate-600'"
              >
                {{ $t("pet.todo.globalPending") }}
              </h3>
            </div>

            <div
              v-if="globalPendingTodos.length === 0"
              class="py-6 text-center text-xs font-medium"
              :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
            >
              {{ $t("pet.todo.noPending") }}
            </div>

            <!-- 任务行卡片化 -->
            <div
              v-for="todo in globalPendingTodos"
              :key="'global-' + todo.id"
              @click="openEdit(todo)"
              class="relative flex cursor-pointer items-center justify-between overflow-hidden rounded-xl border p-3 shadow-sm transition-colors duration-300"
              :class="
                isDarkMode ? 'border-sky-400/20 bg-slate-900/50' : 'border-sky-200/70 bg-white/55'
              "
            >
              <!-- 优先级左侧强调线 -->
              <div
                class="absolute top-0 left-0 h-full w-[3px] bg-(--accent-color) opacity-80"
              ></div>

              <div class="flex min-w-0 flex-1 items-center gap-3 pl-2">
                <button
                  @click.stop="completeTodo(todo)"
                  class="group flex size-[18px] shrink-0 items-center justify-center rounded border-2 transition-all"
                  :class="
                    isDarkMode
                      ? 'border-slate-500 hover:border-(--accent-color)'
                      : 'border-slate-300 hover:border-(--accent-color)'
                  "
                >
                  <Check
                    class="size-3 text-(--accent-color) opacity-0 transition-opacity group-hover:opacity-100"
                  />
                </button>

                <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                  <div class="flex items-center gap-1.5">
                    <span
                      class="max-w-[45%] truncate rounded px-1.5 py-px font-mono text-[10px] font-bold"
                      :class="isDarkMode ? 'bg-slate-700 text-sky-400' : 'bg-sky-100 text-sky-600'"
                    >
                      {{ todo.groupTitle }}
                    </span>
                    <div class="flex">
                      <Star
                        v-for="s in 5"
                        :key="'star-global-' + todo.id + '-' + s"
                        class="size-2.5"
                        :class="
                          s <= todo.priority
                            ? 'fill-(--accent-color) text-(--accent-color)'
                            : isDarkMode
                              ? 'text-slate-600'
                              : 'text-slate-300'
                        "
                      />
                    </div>
                  </div>
                  <p
                    class="truncate text-[13px] leading-snug font-medium"
                    :class="isDarkMode ? 'text-slate-200' : 'text-slate-700'"
                  >
                    {{ todo.text }}
                  </p>
                  <div
                    v-if="todo.deadline"
                    class="flex items-center gap-1 font-mono text-[10px] font-bold"
                    :class="isOverdue(todo) ? 'text-red-400' : 'text-(--accent-color)'"
                  >
                    <CalendarClock class="size-3" />
                    <span>{{ formatDeadline(todo.deadline) }}</span>
                    <BellRing v-if="todo.remindBeforeMinutes" class="size-3" />
                  </div>
                </div>
              </div>
            </div>
          </div>

          <!-- 已完成历史 -->
          <div v-if="globalCompletedTodos.length > 0" class="space-y-2 pt-1">
            <button
              @click="showCompleted = !showCompleted"
              class="flex items-center gap-1.5 px-1 transition-colors"
              :class="
                isDarkMode
                  ? 'text-slate-400 hover:text-sky-400'
                  : 'text-slate-500 hover:text-sky-600'
              "
            >
              <component :is="showCompleted ? ChevronDown : ChevronRight" class="size-3.5" />
              <span class="font-mono text-[10px] font-bold tracking-widest uppercase">
                {{ $t("pet.todo.completedHistory", { count: globalCompletedTodos.length }) }}
              </span>
            </button>

            <div v-if="showCompleted" class="space-y-1.5 pl-1.5">
              <div
                v-for="todo in globalCompletedTodos"
                :key="'done-' + todo.id"
                class="flex items-center justify-between rounded-lg border p-2.5 opacity-60 transition-opacity hover:opacity-100"
                :class="
                  isDarkMode ? 'border-sky-400/15 bg-slate-900/30' : 'border-sky-200/60 bg-white/40'
                "
              >
                <div class="flex min-w-0 flex-1 items-center gap-2.5 pl-0.5">
                  <CheckCircle class="size-3.5 shrink-0 text-emerald-500" />
                  <span
                    class="max-w-[28%] truncate rounded border px-1 font-mono text-[10px]"
                    :class="
                      isDarkMode
                        ? 'border-slate-600 text-slate-400'
                        : 'border-slate-300 text-slate-500'
                    "
                  >
                    {{ todo.groupTitle }}
                  </span>
                  <p
                    class="truncate text-xs line-through"
                    :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
                  >
                    {{ todo.text }}
                  </p>
                </div>
                <button
                  @click.stop="undoComplete(todo)"
                  class="ml-2 shrink-0 font-mono text-[10px] font-bold transition-colors"
                  :class="
                    isDarkMode
                      ? 'text-sky-400 hover:text-sky-300'
                      : 'text-sky-600 hover:text-sky-500'
                  "
                >
                  UNDO
                </button>
              </div>
            </div>
          </div>
        </div>

        <!-- ================= 视图 2：特定任务组详情 ================= -->
        <div v-if="activePage === 'todo_detail'" class="space-y-2">
          <div
            v-if="activeTodoGroup.todos.length === 0"
            class="flex flex-col items-center justify-center py-14 text-center"
            :class="isDarkMode ? 'text-slate-500' : 'text-slate-400'"
          >
            <Inbox class="mb-3 size-10 opacity-50" />
            <p class="text-xs font-medium">{{ $t("pet.todo.emptyGroup") }}</p>
          </div>

          <div
            v-for="(todo, idx) in activeTodoGroup.todos"
            :key="'detail-todo-' + todo.id"
            @click="openEdit(todo)"
            class="group relative flex cursor-pointer items-center justify-between overflow-hidden rounded-xl border p-3 shadow-sm transition-colors duration-300"
            :class="[
              isDarkMode ? 'border-sky-400/20 bg-slate-900/50' : 'border-sky-200/70 bg-white/55',
              todo.completed ? 'opacity-50' : '',
            ]"
          >
            <!-- 任务状态侧边线 -->
            <div
              class="absolute top-0 left-0 h-full w-[3px]"
              :class="todo.completed ? 'bg-emerald-500' : 'bg-(--accent-color)'"
            ></div>

            <div class="flex min-w-0 flex-1 items-center gap-3 pl-2">
              <!-- 勾选框 -->
              <button
                @click.stop="todo.completed ? undoComplete(todo) : completeTodo(todo)"
                class="flex size-[18px] shrink-0 items-center justify-center rounded border-2 transition-all"
                :class="
                  todo.completed
                    ? 'border-emerald-500 bg-emerald-500'
                    : isDarkMode
                      ? 'border-slate-500 hover:border-(--accent-color)'
                      : 'border-slate-300 hover:border-(--accent-color)'
                "
              >
                <Check v-if="todo.completed" class="size-3 text-white" />
              </button>

              <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                <p
                  class="truncate text-[13px] leading-snug font-medium transition-all"
                  :class="[
                    isDarkMode ? 'text-slate-200' : 'text-slate-700',
                    todo.completed ? 'text-slate-500 line-through' : '',
                  ]"
                >
                  {{ todo.text }}
                </p>
                <div class="flex items-center gap-2">
                  <div class="flex">
                    <Star
                      v-for="s in 5"
                      :key="'star-detail-' + todo.id + '-' + s"
                      class="size-2.5"
                      :class="
                        s <= todo.priority
                          ? 'fill-(--accent-color) text-(--accent-color)'
                          : isDarkMode
                            ? 'text-slate-600'
                            : 'text-slate-300'
                      "
                    />
                  </div>
                  <span
                    v-if="todo.deadline"
                    class="flex items-center gap-1 font-mono text-[10px] font-bold"
                    :class="isOverdue(todo) ? 'text-red-400' : 'text-(--accent-color)'"
                  >
                    <CalendarClock class="size-3" />
                    <span>{{ formatDeadline(todo.deadline) }}</span>
                    <BellRing v-if="todo.remindBeforeMinutes" class="size-3" />
                  </span>
                </div>
              </div>
            </div>

            <!-- 删除按钮 -->
            <button
              @click.stop="removeItem(idx)"
              class="ml-1.5 shrink-0 rounded-md p-1.5 text-slate-400 opacity-0 transition-all group-hover:opacity-100 hover:bg-red-500/10 hover:text-red-500"
            >
              <Trash2 class="size-4" />
            </button>
          </div>
        </div>
      </div>
    </article>

    <!-- BaseModal 使用同样的输入框样式体系 -->
    <BaseModal
      :show="showModal"
      :title="modalTitle"
      theme="stage"
      :stage-light="!isDarkMode"
      @close="showModal = false"
      @confirm="confirmCreate"
    >
      <template v-if="modalMode === 'group'">
        <div class="space-y-1.5">
          <label
            class="font-mono text-[10px] font-bold tracking-wider"
            :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
            >GROUP NAME</label
          >
          <input
            v-model="formData.groupTitle"
            :placeholder="$t('pet.todo.groupNamePlaceholder')"
            class="stage-field"
          />
        </div>
      </template>

      <template v-else>
        <div class="space-y-3">
          <div class="space-y-1.5">
            <label
              class="font-mono text-[10px] font-bold tracking-wider"
              :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
              >TASK CONTENT</label
            >
            <input
              v-model="formData.todoText"
              :placeholder="$t('pet.todo.taskContentPlaceholder')"
              class="stage-field"
            />
          </div>

          <div class="stage-card flex items-center gap-2.5 p-2.5">
            <span
              class="font-mono text-[10px] font-bold tracking-wider uppercase"
              :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
              >{{ $t("pet.todo.priority") }}</span
            >
            <div class="ml-auto flex items-center gap-0.5">
              <button
                v-for="s in 5"
                :key="'prio-' + s"
                @click="formData.priority = s"
                class="transform transition-transform focus:outline-none active:scale-125"
              >
                <Star
                  class="size-[18px]"
                  :class="
                    s <= formData.priority
                      ? 'fill-(--accent-color) text-(--accent-color)'
                      : isDarkMode
                        ? 'text-slate-600'
                        : 'text-slate-300'
                  "
                />
              </button>
            </div>
          </div>

          <!-- 截止时间（可选） -->
          <div class="stage-card flex items-center gap-2.5 p-2.5">
            <CalendarClock
              class="size-4 shrink-0"
              :class="isDarkMode ? 'text-slate-400' : 'text-slate-500'"
            />
            <input
              v-model="formData.deadline"
              type="datetime-local"
              class="min-w-0 flex-1 border-none bg-transparent text-sm outline-none"
              :class="isDarkMode ? 'text-slate-200' : 'text-slate-700'"
            />
            <button
              v-if="formData.deadline"
              @click="formData.deadline = ''"
              class="shrink-0 text-slate-400 hover:text-red-400"
            >
              <Cross class="size-4" />
            </button>
          </div>

          <!-- 提前提醒（可选，依赖截止时间） -->
          <div class="stage-card flex items-center gap-2.5 p-2.5">
            <BellRing
              class="size-4 shrink-0"
              :class="
                formData.deadline
                  ? isDarkMode
                    ? 'text-slate-400'
                    : 'text-slate-500'
                  : 'text-slate-300'
              "
            />
            <select
              v-model="formData.remindBeforeMinutes"
              :disabled="!formData.deadline"
              class="min-w-0 flex-1 border-none bg-transparent text-sm outline-none disabled:text-slate-400"
              :class="[isDarkMode ? 'select-dark text-slate-200' : 'text-slate-700']"
            >
              <option v-for="opt in reminderOptions" :key="String(opt.value)" :value="opt.value">
                {{ opt.label }}
              </option>
            </select>
          </div>
        </div>
      </template>
    </BaseModal>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, reactive, watch, onMounted } from "vue";
import { useI18n } from "vue-i18n";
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
  ArrowLeft,
  Cross,
  CalendarClock,
  BellRing,
} from "@lucide/vue";
import { getSchedules, saveSchedules } from "../../../../api/services/schedule";
import BaseModal from "@/components/ui/BaseModal.vue";

// 必须接收暗色模式状态
defineProps<{
  isDarkMode: boolean;
}>();

const showCompleted = ref(false);
const selectedTodoGroupId = ref<string | null>(null);
const initialized = ref(false);
const { t } = useI18n();

const activePage = ref<"todo_detail" | "todo_groups">("todo_groups");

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
    initialized.value = true;
  }
};

watch(
  todoGroups,
  async (newVal) => {
    if (!initialized.value) return;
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
    return { title: "", todos: [] };
  }
  return todoGroups.value[selectedTodoGroupId.value] || { title: "", todos: [] };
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

/** 按 gid 还原原始条目对象（全局视图传来的是副本，详情视图是原始引用） */
const resolveOriginal = (
  todo: TodoItem | TodoItemWithGroup,
  gid?: string | null,
): TodoItem | undefined => {
  const targetGid = gid ?? (todo as TodoItemWithGroup).gid ?? selectedTodoGroupId.value;
  if (!targetGid) return undefined;
  return todoGroups.value[targetGid]?.todos.find((t) => t.id === todo.id);
};

const completeTodo = (todo: TodoItem | TodoItemWithGroup) => {
  const targetTodo = resolveOriginal(todo);
  if (targetTodo) {
    targetTodo.completed = true;
  }
};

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
  // 如果删除的是当前选中的组，返回总览
  if (selectedTodoGroupId.value === id) {
    activePage.value = "todo_groups";
    selectedTodoGroupId.value = null;
  }
};

const selectTodoGroup = (id: string) => {
  selectedTodoGroupId.value = id;
  activePage.value = "todo_detail";
};

const showModal = ref(false);
/** 弹窗场景。不能只看 activePage：分组总览页也能点开待办条目做编辑。 */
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

const reminderOptions = computed(() => [
  { value: null as number | null, label: t("pet.todo.reminderOff") },
  { value: 5, label: t("pet.todo.reminderMinutes", { count: 5 }) },
  { value: 15, label: t("pet.todo.reminderMinutes", { count: 15 }) },
  { value: 30, label: t("pet.todo.reminderMinutes", { count: 30 }) },
  { value: 60, label: t("pet.todo.reminderHours", { count: 1 }) },
  { value: 1440, label: t("pet.todo.reminderDays", { count: 1 }) },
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

const modalTitle = computed(() => {
  if (modalMode.value === "group") return t("pet.todo.newGroup");
  return editingId.value !== null ? t("pet.todo.editTask") : t("pet.todo.newTask");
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
  modalMode.value = activePage.value === "todo_groups" ? "group" : "task";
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
    if (!formData.groupTitle.trim()) return;
    const newId = "t" + Date.now();
    todoGroups.value[newId] = {
      title: formData.groupTitle,
      todos: [],
    };
  } else {
    if (!formData.todoText.trim()) return;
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
