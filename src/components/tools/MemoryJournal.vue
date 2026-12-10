<template>
  <div
    class="memory-journal flex h-full min-h-0 w-full items-center justify-center px-3 pt-2 pb-5 sm:px-6 sm:pt-4 sm:pb-7"
  >
    <JournalBook
      class="max-w-[1240px]"
      glass
      :title="t('ui.memory.journalTitle')"
      :icon="NotebookTabs"
      :stamp="Sparkles"
      progress-label=""
      :completed="0"
      :total="0"
      :page-label="current?.label"
    >
      <template #index>
        <div class="my-2 flex flex-wrap items-center justify-between gap-2 md:mb-4">
          <strong v-if="role" class="truncate text-sm" :title="role.roleName">
            {{ role.roleName }}
          </strong>
          <span v-if="role?.roleSubTitle" class="truncate text-xs text-(--muted)">
            {{ role.roleSubTitle }}
          </span>
        </div>
        <nav
          class="flex flex-wrap gap-1 border-t border-(--rule) pt-2 md:flex-col md:gap-0.5"
          :aria-label="t('ui.memory.title')"
        >
          <button
            v-for="item in tabs"
            :key="item.key"
            type="button"
            :class="tabClass"
            :aria-current="tab === item.key ? 'page' : undefined"
            @click="tab = item.key"
          >
            <component :is="item.icon" :size="15" class="shrink-0" />
            <span class="min-w-0 flex-1 truncate text-left">{{ item.label }}</span>
          </button>
        </nav>
      </template>

      <header
        v-if="current"
        class="relative mx-4 flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-(--rule) pt-3 pb-2 after:absolute after:-bottom-px after:left-0 after:w-[42px] after:border-b-2 after:border-(--accent-color) md:mx-7 md:pt-6 md:pb-3"
      >
        <component :is="current.icon" :size="19" class="shrink-0 text-(--accent-color)" />
        <h3 class="min-w-0 flex-1 text-lg font-bold break-words md:text-2xl">
          {{ current.label }}
        </h3>
        <button
          v-if="tab === 'impressions'"
          type="button"
          class="stage-btn shrink-0"
          @click="impressions?.refresh()"
        >
          <RefreshCw :size="15" />
          {{ t("ui.memory.refresh") }}
        </button>
      </header>

      <div
        class="flex min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] flex-col overflow-y-auto overscroll-contain px-4 py-3 md:px-6 md:py-4"
      >
        <p
          v-if="current && tab !== 'recall' && tab !== 'context'"
          class="mb-4 text-sm leading-relaxed text-(--muted)"
        >
          {{ current.hint }}
        </p>

        <p v-if="!role" class="py-8 text-sm text-(--muted)">
          {{ t("ui.memory.noRole") }}
        </p>
        <template v-else>
          <MemoryRelations
            v-if="visited.has('relations')"
            v-show="tab === 'relations'"
            :role="role"
            :avatar-url="avatarUrl"
          />
          <MemoryImpressions
            v-if="visited.has('impressions')"
            v-show="tab === 'impressions'"
            ref="impressions"
            :role="role"
          />
          <MemoryNotes v-if="visited.has('notes')" v-show="tab === 'notes'" :role="role" />
          <MemoryRecall v-if="visited.has('recall')" v-show="tab === 'recall'" :role="role" />
          <MemoryContext v-if="visited.has('context')" v-show="tab === 'context'" :role="role" />
        </template>
      </div>
    </JournalBook>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  Activity,
  Clock,
  NotebookPen,
  NotebookTabs,
  RefreshCw,
  Sparkles,
  UsersRound,
} from "@lucide/vue";
import type { GameRole } from "@/stores/modules/game/state";
import JournalBook from "@/components/ui/JournalBook.vue";
import MemoryRelations from "./memory/MemoryRelations.vue";
import MemoryImpressions from "./memory/MemoryImpressions.vue";
import MemoryNotes from "./memory/MemoryNotes.vue";
import MemoryRecall from "./memory/MemoryRecall.vue";
import MemoryContext from "./memory/MemoryContext.vue";

type MemoryTab = "relations" | "impressions" | "notes" | "recall" | "context";

defineProps<{ role?: GameRole; avatarUrl?: string }>();
const { t } = useI18n();

const tab = ref<MemoryTab>("notes");
const visited = ref(new Set<MemoryTab>(["notes"]));
const impressions = ref<InstanceType<typeof MemoryImpressions> | null>(null);
const tabClass =
  "index-entry flex items-center gap-2 rounded-r-sm border-l-2 border-transparent px-2.5 py-2 text-left text-sm text-(--muted) hover:text-(--accent-color) aria-[current=page]:border-(--accent-color) aria-[current=page]:bg-(--slip) aria-[current=page]:font-[650] aria-[current=page]:text-(--accent-color)";

const tabs = computed(() => [
  {
    key: "notes" as const,
    icon: NotebookPen,
    label: t("ui.memory.tab.notes"),
    hint: t("ui.memory.hint.notes"),
  },
  {
    key: "impressions" as const,
    icon: Sparkles,
    label: t("ui.memory.tab.impressions"),
    hint: t("ui.memory.hint.impressions"),
  },
  {
    key: "recall" as const,
    icon: Clock,
    label: t("ui.memory.tab.recall"),
    hint: t("ui.memory.hint.recall"),
  },
  {
    key: "context" as const,
    icon: Activity,
    label: t("ui.memory.tab.context"),
    hint: t("ui.memory.hint.context"),
  },
  {
    key: "relations" as const,
    icon: UsersRound,
    label: t("ui.memory.tab.relations"),
    hint: t("ui.memory.hint.relations"),
  },
]);
const current = computed(() => tabs.value.find((item) => item.key === tab.value));

// 首次访问才挂载，之后用 v-show 保留编辑状态。
watch(tab, (value) => {
  if (!visited.value.has(value)) visited.value = new Set([...visited.value, value]);
});
</script>
