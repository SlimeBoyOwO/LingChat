<template>
  <!-- 视图：日程主题列表 -->
  <div v-if="uiStore.scheduleView === 'schedule_groups'">
    <div
      v-if="Object.keys(scheduleGroups).length === 0"
      class="flex flex-col items-center gap-3 py-20 text-sm text-(--muted)"
    >
      <Inbox :size="32" :stroke-width="1.4" />
      <p>{{ $t("ui.schedulePage.emptyGroups") }}</p>
    </div>
    <div v-else class="grid grid-cols-1 gap-4 lg:grid-cols-2">
      <div
        v-for="(group, id) in scheduleGroups"
        :key="id"
        class="group stage-card stage-card-link relative flex flex-col p-5"
        @click="selectGroup(id)"
      >
        <button
          type="button"
          class="stage-icon-btn absolute top-3 right-3 hover:text-red-300"
          :aria-label="$t('common.delete')"
          @click.stop="removeScheduleGroup(id)"
        >
          <Trash2 :size="16" />
        </button>
        <span
          class="grid size-10 place-items-center rounded-full border border-(--stage-accent)/50 text-(--stage-accent)"
        >
          <FolderKanban :size="19" :stroke-width="1.6" />
        </span>
        <h3 class="mt-3 pe-8 text-base font-semibold break-words">{{ group.title }}</h3>
        <p v-if="group.description" class="mt-1 line-clamp-2 text-sm text-(--muted)">
          {{ group.description }}
        </p>
        <div class="mt-auto pt-4">
          <div
            class="flex items-center justify-between border-t border-(--rule) pt-3 text-xs text-(--muted)"
          >
            <span class="tabular-nums">{{
              $t("ui.schedulePage.itemCount", { count: group.items.length })
            }}</span>
            <ArrowRight :size="15" class="transition-transform group-hover:translate-x-0.5" />
          </div>
        </div>
      </div>
    </div>
  </div>

  <!-- 视图：日程详情列表 -->
  <ol v-if="uiStore.scheduleView === 'schedule_detail'" class="mx-auto max-w-3xl">
    <li
      v-if="activeGroup.items.length === 0"
      class="flex flex-col items-center gap-3 py-20 text-sm text-(--muted)"
    >
      <Inbox :size="32" :stroke-width="1.4" />
      <p>{{ $t("ui.schedulePage.emptyItems") }}</p>
    </li>
    <li
      v-for="(item, idx) in activeGroup.items"
      :key="idx"
      class="group flex items-start gap-4 border-b border-(--rule) py-4 last:border-b-0"
    >
      <span
        class="font-journal mt-0.5 w-14 shrink-0 text-lg leading-tight font-semibold text-(--binding) tabular-nums"
        >{{ item.time || "--:--" }}</span
      >
      <div class="min-w-0 flex-1">
        <h4 class="font-semibold break-words">{{ item.name }}</h4>
        <p v-if="item.content" class="mt-1 text-sm break-words text-(--muted)">
          {{ item.content }}
        </p>
      </div>
      <button
        type="button"
        class="stage-icon-btn hover:text-red-300"
        :aria-label="$t('common.delete')"
        @click="removeScheduleItem(idx)"
      >
        <Trash2 :size="16" />
      </button>
    </li>
  </ol>

  <!-- 引入通用模态框 -->
  <BaseModal
    :show="showModal"
    :title="modalTitle"
    theme="stage"
    @close="showModal = false"
    @confirm="confirmCreate"
  >
    <!-- 场景1：新建日程组 -->
    <template v-if="uiStore.scheduleView === 'schedule_groups'">
      <input
        v-model="formData.groupTitle"
        :placeholder="$t('ui.schedulePage.groupNamePlaceholder')"
        class="stage-field"
      />
      <textarea
        v-model="formData.groupDesc"
        :placeholder="$t('ui.schedulePage.groupDescPlaceholder')"
        rows="3"
        class="stage-field resize-none"
      ></textarea>
    </template>

    <!-- 场景2：新建日程项 -->
    <template v-else>
      <input
        v-model="formData.itemName"
        :placeholder="$t('ui.schedulePage.itemNamePlaceholder')"
        class="stage-field"
      />
      <input v-model="formData.itemTime" type="time" class="stage-field" />
      <textarea
        v-model="formData.itemContent"
        :placeholder="$t('ui.schedulePage.itemContentPlaceholder')"
        rows="2"
        class="stage-field resize-none"
      ></textarea>
    </template>
  </BaseModal>
</template>

<script setup lang="ts">
import { ref, computed, reactive, watch, onMounted } from "vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import { ArrowRight, Trash2, FolderKanban, Inbox } from "@lucide/vue";
import { getSchedules, saveSchedules } from "@/api/services/schedule";
import { useI18n } from "vue-i18n";

import BaseModal from "@/components/ui/BaseModal.vue";

const { t } = useI18n();
const uiStore = useUIStore();

// 数据存储
interface ScheduleItem {
  name: string;
  time: string;
  content: string;
}

interface ScheduleGroup {
  title: string;
  description: string;
  items: ScheduleItem[];
}

const scheduleGroups = ref<Record<string, ScheduleGroup>>({});
const loaded = ref(false);
const preventFirstSave = ref(true);

const loadData = async () => {
  try {
    const data = await getSchedules();
    if (data && data.scheduleGroups) {
      scheduleGroups.value = data.scheduleGroups;
    }
  } catch (e) {
    console.error("Failed to load schedules", e);
  } finally {
    loaded.value = true;
  }
};

watch(
  scheduleGroups,
  async (newVal) => {
    if (!loaded.value) return;
    if (preventFirstSave.value) {
      preventFirstSave.value = false;
      return;
    }
    try {
      await saveSchedules({ scheduleGroups: newVal });
    } catch (e) {
      console.error("Failed to save schedules", e);
    }
  },
  { deep: true },
);

onMounted(() => {
  loadData();
});

const activeGroup = computed(() => {
  if (!selectedGroupId.value) {
    return { items: [] };
  }
  return scheduleGroups.value[selectedGroupId.value] || { items: [] };
});

const removeScheduleItem = (idx: number) => {
  activeGroup.value.items.splice(idx, 1);
};

const removeScheduleGroup = (id: string) => {
  delete scheduleGroups.value[id];
};

const selectedGroupId = ref<string | null>(null);

const selectGroup = (id: string) => {
  selectedGroupId.value = id;
  uiStore.scheduleView = "schedule_detail";
};

// 模态框状态
const showModal = ref(false);
const formData = reactive({
  groupTitle: "",
  groupDesc: "",
  itemName: "",
  itemTime: "",
  itemContent: "",
});

// 动态标题
const modalTitle = computed(() => {
  return uiStore.scheduleView === "schedule_groups"
    ? t("ui.schedulePage.newGroup")
    : t("ui.schedulePage.newItem");
});

// 父组件调用的方法
const handleCreate = () => {
  // 重置表单
  formData.groupTitle = "";
  formData.groupDesc = "";
  formData.itemName = "";
  formData.itemTime = "";
  formData.itemContent = "";

  showModal.value = true;
};

// 确认创建逻辑
const confirmCreate = () => {
  if (uiStore.scheduleView === "schedule_groups") {
    // 创建主题逻辑
    const newId = "g" + Date.now();
    scheduleGroups.value[newId] = {
      title: formData.groupTitle,
      description: formData.groupDesc,
      items: [],
    };
  } else if (selectedGroupId.value) {
    // 创建日程项逻辑
    const group = scheduleGroups.value[selectedGroupId.value];
    if (group) {
      group.items.push({
        name: formData.itemName,
        time: formData.itemTime,
        content: formData.itemContent,
      });
    }
  }
  showModal.value = false;
};

defineExpose({ handleCreate });
</script>
