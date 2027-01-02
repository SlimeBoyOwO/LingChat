<template>
  <div
    v-if="uiStore.scheduleView === 'calendar'"
    class="grid gap-6"
    :class="
      uiStore.isNarrowScreen ? 'grid-cols-1' : 'grid-cols-[minmax(0,1fr)_minmax(220px,300px)]'
    "
  >
    <section class="min-w-0">
      <div class="mb-3 flex items-center justify-between">
        <button
          type="button"
          class="stage-icon-btn"
          :aria-label="$t('ui.calendarPage.prevMonth')"
          @click="changeMonth(-1)"
        >
          <ChevronLeft :size="19" />
        </button>
        <h3 class="text-lg font-bold tabular-nums md:text-xl">
          {{ $t("ui.calendarPage.yearMonth", { year: calendarYear, month: calendarMonth + 1 }) }}
        </h3>
        <button
          type="button"
          class="stage-icon-btn"
          :aria-label="$t('ui.calendarPage.nextMonth')"
          @click="changeMonth(1)"
        >
          <ChevronRight :size="19" />
        </button>
      </div>
      <div
        class="grid grid-cols-7 border-b border-(--rule) pb-2 text-center text-xs text-(--muted)"
      >
        <span v-for="d in weekDays" :key="d">{{ d }}</span>
      </div>
      <div class="mt-2 grid grid-cols-7 gap-1">
        <div
          v-for="(day, idx) in calendarDays"
          :key="'day-' + idx"
          class="flex min-h-[clamp(52px,9vh,88px)] min-w-0 cursor-pointer flex-col rounded-lg p-1.5 transition-colors hover:bg-white/8"
          :class="{ 'opacity-35': !day.currentMonth }"
          @click="selectDate(day)"
        >
          <span
            class="grid size-6 place-items-center rounded-full text-sm tabular-nums"
            :class="day.today ? 'bg-(--stage-accent) font-semibold text-(--stage-on-accent)' : ''"
            >{{ day.date }}</span
          >
          <span
            v-for="event in getEvents(day)"
            :key="'event-' + event.id"
            class="mt-1 truncate rounded bg-(--binding)/20 px-1.5 py-px text-[10px] text-(--binding)"
          >
            {{ event.title }}
          </span>
        </div>
      </div>
    </section>

    <section class="flex min-h-0 min-w-0 flex-col">
      <h3 class="mb-2 flex items-center gap-2 border-b border-(--rule) pb-2 font-semibold">
        <CalendarHeart :size="17" class="text-(--stage-accent)" />
        {{ $t("ui.calendarPage.title") }}
      </h3>
      <p v-if="sortedEvents.length === 0" class="py-8 text-center text-sm text-(--muted)">
        {{ $t("ui.calendarPage.empty") }}
      </p>
      <div
        v-for="event in sortedEvents"
        :key="event.id"
        class="group flex cursor-pointer items-start gap-2 border-b border-(--rule) py-3 last:border-b-0"
        @click="selectEvent(event)"
      >
        <div class="min-w-0 flex-1">
          <p class="text-xs text-(--binding) tabular-nums">{{ formatDate(event.date) }}</p>
          <h4 class="mt-0.5 font-medium break-words group-hover:text-(--stage-accent)">
            {{ event.title }}
          </h4>
          <p v-if="event.desc" class="mt-0.5 line-clamp-2 text-xs text-(--muted)">
            {{ event.desc }}
          </p>
        </div>
        <button
          type="button"
          class="stage-icon-btn size-7 hover:text-red-300"
          :aria-label="$t('common.delete')"
          @click.stop="deleteEvent(event.id)"
        >
          <Trash2 :size="15" />
        </button>
      </div>
    </section>

    <BaseModal
      :show="showAddEventModal"
      :title="$t('ui.calendarPage.add')"
      theme="stage"
      @close="showAddEventModal = false"
    >
      <label class="block">
        <span :class="labelClass">{{ $t("ui.calendarPage.titleLabel") }}</span>
        <input
          v-model="newEvent.title"
          type="text"
          class="stage-field"
          :placeholder="$t('ui.calendarPage.titlePlaceholder')"
        />
      </label>
      <label class="block">
        <span :class="labelClass">{{ $t("ui.calendarPage.dateLabel") }}</span>
        <input v-model="newEvent.date" type="date" class="stage-field" />
      </label>
      <label class="block">
        <span :class="labelClass">{{ $t("ui.calendarPage.descLabel") }}</span>
        <textarea
          v-model="newEvent.desc"
          class="stage-field resize-none"
          rows="3"
          :placeholder="$t('ui.calendarPage.descPlaceholder')"
        ></textarea>
      </label>
      <label class="block">
        <span :class="labelClass">{{ $t("ui.calendarPage.cycleLabel") }}</span>
        <select v-model="newEvent.cycle" class="stage-field">
          <option value="">{{ $t("ui.calendarPage.cycleNone") }}</option>
          <option value="yearly">{{ $t("ui.calendarPage.cycleYearly") }}</option>
          <option value="monthly">{{ $t("ui.calendarPage.cycleMonthly") }}</option>
          <option value="weekly">{{ $t("ui.calendarPage.cycleWeekly") }}</option>
        </select>
      </label>
      <template #footer>
        <div class="flex justify-end gap-2">
          <button type="button" class="stage-btn" @click="showAddEventModal = false">
            {{ $t("ui.calendarPage.cancel") }}
          </button>
          <button type="button" class="stage-btn-primary" @click="addEvent">
            {{ $t("ui.calendarPage.addConfirm") }}
          </button>
        </div>
      </template>
    </BaseModal>

    <BaseModal
      :show="!!selectedEvent"
      :title="selectedEvent?.title ?? ''"
      theme="stage"
      @close="selectedEvent = null"
    >
      <dl v-if="selectedEvent" class="space-y-3 text-sm">
        <div>
          <dt :class="labelClass">{{ $t("ui.calendarPage.detailDateLabel") }}</dt>
          <dd>{{ formatDate(selectedEvent.date) }}</dd>
        </div>
        <div v-if="selectedEvent.desc">
          <dt :class="labelClass">{{ $t("ui.calendarPage.detailDescLabel") }}</dt>
          <dd class="break-words whitespace-pre-line">{{ selectedEvent.desc }}</dd>
        </div>
        <div v-if="selectedEvent.cycle">
          <dt :class="labelClass">{{ $t("ui.calendarPage.detailCycleLabel") }}</dt>
          <dd>{{ getCycleText(selectedEvent.cycle) }}</dd>
        </div>
      </dl>
      <template #footer>
        <div class="flex justify-end">
          <button type="button" class="stage-btn" @click="selectedEvent = null">
            {{ $t("ui.calendarPage.close") }}
          </button>
        </div>
      </template>
    </BaseModal>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, watch, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { useUIStore } from "@/stores/modules/ui/ui";
import { CalendarHeart, ChevronRight, ChevronLeft, Trash2 } from "@lucide/vue";
import BaseModal from "@/components/ui/BaseModal.vue";
import { getSchedules, saveSchedules } from "@/api/services/schedule";

const { t } = useI18n();
const uiStore = useUIStore();
const labelClass = "mb-1 block text-xs text-(--muted)";

// 数据存储
interface ImportantDay {
  id: string;
  date: string;
  title: string;
  desc?: string;
  cycle?: string; // 日期周期
}
interface Day {
  date: number;
  month: number;
  year: number;
  currentMonth: boolean;
}

const importantDays = ref<ImportantDay[]>([]);
const calendarInitialized = ref(false);
const preventFirstSave = ref(true);

const loadData = async () => {
  try {
    const data = await getSchedules();
    // 注意：这里要确保 data.importantDays 存在，否则给空数组
    importantDays.value = data.importantDays || [];
    calendarInitialized.value = true;
  } catch (e) {
    console.error("Failed to load calendar events", e);
  }
};

// 3. 监听并保存
watch(
  importantDays,
  async (newVal) => {
    if (!calendarInitialized.value) return;
    if (preventFirstSave.value) {
      preventFirstSave.value = false;
      return;
    }
    try {
      await saveSchedules({ importantDays: newVal });
    } catch (e) {
      console.error("Failed to save calendar events", e);
    }
  },
  { deep: true },
);

onMounted(() => {
  loadData();
});

// Calendar Logic
const calendarDate = ref(new Date());
const calendarYear = computed(() => calendarDate.value.getFullYear());
const calendarMonth = computed(() => calendarDate.value.getMonth());
const weekDays = computed(() => [
  t("ui.calendarPage.week.sun"),
  t("ui.calendarPage.week.mon"),
  t("ui.calendarPage.week.tue"),
  t("ui.calendarPage.week.wed"),
  t("ui.calendarPage.week.thu"),
  t("ui.calendarPage.week.fri"),
  t("ui.calendarPage.week.sat"),
]);
const selectedDate = ref<Day | null>(null);

const calendarDays = computed(() => {
  const days = [];
  const firstDay = new Date(calendarYear.value, calendarMonth.value, 1);
  const lastDay = new Date(calendarYear.value, calendarMonth.value + 1, 0);
  const prevLastDay = new Date(calendarYear.value, calendarMonth.value, 0);
  const nextFirstDay = new Date(calendarYear.value, calendarMonth.value + 1, 1);

  for (let i = firstDay.getDay(); i > 0; i--) {
    days.push({
      date: prevLastDay.getDate() - i + 1,
      month: prevLastDay.getMonth(),
      year: prevLastDay.getFullYear(),
      currentMonth: false,
    });
  }
  const today = new Date();
  for (let i = 1; i <= lastDay.getDate(); i++) {
    days.push({
      date: i,
      month: calendarMonth.value,
      year: calendarYear.value,
      currentMonth: true,
      today:
        today.getDate() === i &&
        today.getMonth() === calendarMonth.value &&
        today.getFullYear() === calendarYear.value,
    });
  }
  const remaining = 42 - days.length;
  for (let i = 1; i <= remaining; i++) {
    days.push({
      date: i,
      month: nextFirstDay.getMonth(),
      year: nextFirstDay.getFullYear(),
      currentMonth: false,
    });
  }
  return days;
});

const changeMonth = (offset: number) => {
  calendarDate.value = new Date(calendarYear.value, calendarMonth.value + offset, 1);
};
const selectDate = (day: Day) => {
  selectedDate.value = day;
  // openModal()
};
const getEvents = (day: Day) => {
  const ds = `${day.year}-${String(day.month + 1).padStart(
    2,
    "0",
  )}-${String(day.date).padStart(2, "0")}`;
  return importantDays.value.filter((e) => e.date === ds);
};

// 排序后的事件列表（按日期升序）
const sortedEvents = computed(() => {
  return [...importantDays.value].sort(
    (a, b) => new Date(a.date).getTime() - new Date(b.date).getTime(),
  );
});

// 格式化日期
const formatDate = (dateString: string) => {
  const date = new Date(dateString);
  return t("ui.calendarPage.fullDate", {
    year: date.getFullYear(),
    month: date.getMonth() + 1,
    day: date.getDate(),
  });
};

// 获取周期文本
const getCycleText = (cycle: string) => {
  const cycleMap: { [key: string]: string } = {
    yearly: t("ui.calendarPage.cycleYearly"),
    monthly: t("ui.calendarPage.cycleMonthly"),
    weekly: t("ui.calendarPage.cycleWeekly"),
  };
  return cycleMap[cycle] || cycle;
};

// 添加事件相关
const showAddEventModal = ref(false);
const selectedEvent = ref<ImportantDay | null>(null);
const newEvent = ref<ImportantDay>({
  id: "",
  date: "",
  title: "",
  desc: "",
  cycle: "",
});

// 添加事件
const addEvent = () => {
  if (!newEvent.value.title || !newEvent.value.date) return;

  const id = Date.now().toString();
  importantDays.value.push({
    ...newEvent.value,
    id,
  });

  // 重置表单
  newEvent.value = {
    id: "",
    date: "",
    title: "",
    desc: "",
    cycle: "",
  };

  showAddEventModal.value = false;
};

// 删除事件
const deleteEvent = (id: string) => {
  importantDays.value = importantDays.value.filter((e) => e.id !== id);
};

// 选择事件
const selectEvent = (event: ImportantDay) => {
  selectedEvent.value = event;
};

const handleCreate = () => {
  showAddEventModal.value = true;
};

defineExpose({
  handleCreate,
});
</script>
