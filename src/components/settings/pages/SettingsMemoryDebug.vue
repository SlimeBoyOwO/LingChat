<template>
  <!-- 永久记忆调试：只读检视，不写任何状态 -->
  <div class="flex h-full min-h-0 flex-1" :class="{ 'flex-col gap-3': uiStore.isNarrowScreen }">
    <!-- 窄屏：角色横向滚动切换 -->
    <div
      v-if="uiStore.isNarrowScreen && roles.length"
      class="stage-segment max-w-full shrink-0 flex-nowrap self-start overflow-x-auto"
    >
      <button
        v-for="role in roles"
        :key="role.roleId"
        type="button"
        class="shrink-0 whitespace-nowrap"
        :aria-pressed="role.roleId === selectedRoleId"
        @click="selectRole(role.roleId)"
      >
        {{ roleName(role) }}
      </button>
    </div>
    <p v-else-if="uiStore.isNarrowScreen" class="shrink-0 text-sm text-(--muted)">
      {{ $t("settings.memoryDebug.noRoles") }}
    </p>

    <!-- 宽屏：左侧角色列表 -->
    <nav
      v-else-if="!uiStore.isNarrowScreen"
      class="flex w-52 shrink-0 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] flex-col gap-0.5 overflow-y-auto border-e border-(--rule) pe-3"
    >
      <h3 class="stage-caption">{{ $t("settings.memoryDebug.rolesTitle") }}</h3>
      <p v-if="roles.length === 0" class="px-1 text-sm text-(--muted)">
        {{ $t("settings.memoryDebug.noRoles") }}
      </p>
      <button
        v-for="role in roles"
        :key="role.roleId"
        type="button"
        class="stage-nav-item flex-col items-start gap-0.5 py-2"
        :aria-current="role.roleId === selectedRoleId ? 'page' : undefined"
        @click="selectRole(role.roleId)"
      >
        <span class="block w-full truncate">{{ roleName(role) }}</span>
        <span class="text-xs font-normal text-(--muted)">
          #{{ role.roleId }} ·
          {{
            role.runtimePresent
              ? role.enabled
                ? $t("settings.memoryDebug.runtimeOn")
                : $t("settings.memoryDebug.runtimeOff")
              : $t("settings.memoryDebug.runtimeAbsent")
          }}
        </span>
      </button>
    </nav>

    <!-- 详情 -->
    <section
      class="min-h-0 min-w-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] space-y-5 overflow-y-auto overscroll-contain"
      :class="{ 'ps-6': !uiStore.isNarrowScreen }"
    >
      <!-- 工具条 -->
      <div class="flex flex-wrap items-center gap-3">
        <h3 v-if="snapshot?.displayName" class="text-base font-semibold">
          {{ snapshot.displayName }}
        </h3>
        <span
          class="rounded-full border px-2 py-0.5 text-xs"
          :class="
            overview?.activeSavePersistent
              ? 'border-(--rule) text-(--muted)'
              : 'border-(--earned)/60 text-(--earned)'
          "
        >
          {{
            overview?.activeSavePersistent
              ? $t("settings.memoryDebug.saveBound", { id: overview?.activeSaveId })
              : $t("settings.memoryDebug.saveNone")
          }}
        </span>
        <button type="button" class="stage-btn ms-auto" :disabled="loading" @click="refreshAll">
          <RefreshCw :size="15" :class="{ 'animate-spin': loading }" />
          {{ loading ? $t("settings.memoryDebug.refreshing") : $t("settings.memoryDebug.refresh") }}
        </button>
      </div>

      <details class="group stage-card">
        <summary :class="SUMMARY">
          <ChevronRight :size="15" :class="CHEVRON" />
          <span class="text-sm font-medium">{{ $t("settings.memoryDebug.recallTitle") }}</span>
        </summary>
        <div class="space-y-3 border-t border-(--rule) px-4 py-3">
          <p class="text-xs leading-relaxed text-(--muted)">
            {{ $t("settings.memoryDebug.recallHint") }}
          </p>
          <p v-if="recallError" class="text-sm text-red-300">{{ recallError }}</p>
          <pre v-else-if="recallSnapshot" :class="[PRE, 'max-h-96 break-words']">{{
            JSON.stringify(recallSnapshot, null, 2)
          }}</pre>
          <p v-else class="text-sm text-(--muted)">
            {{ $t("settings.memoryDebug.recallEmpty") }}
          </p>
        </div>
      </details>

      <p v-if="error" class="rounded-lg bg-red-400/15 p-3 text-sm text-red-300">
        {{ error }}
      </p>
      <p v-else-if="!snapshot" class="text-sm text-(--muted)">
        {{ $t("settings.memoryDebug.selectRoleHint") }}
      </p>

      <!-- 守卫直接判 runtime（而非 snapshot）：模板里 v-else 无法为 computed 收窄类型 -->
      <template v-else-if="runtime">
        <GlassSection
          :title="$t('settings.memoryDebug.triggerTitle')"
          :desc="$t('settings.memoryDebug.triggerHint')"
        >
          <div class="space-y-4 px-4 py-3.5 md:px-5">
            <div>
              <div class="mb-1.5 flex flex-wrap items-baseline justify-between gap-2 text-sm">
                <span>
                  {{
                    $t("settings.memoryDebug.triggerProgress", {
                      visible: runtime.accumulatedVisibleCount,
                      interval: runtime.updateInterval,
                    })
                  }}
                </span>
                <span class="text-xs" :class="reached ? 'text-(--improved)' : 'text-(--muted)'">
                  {{
                    reached
                      ? $t("settings.memoryDebug.triggerReached")
                      : $t("settings.memoryDebug.triggerRemaining", { n: remaining })
                  }}
                </span>
              </div>
              <div class="h-1.5 w-full overflow-hidden rounded-full bg-(--track)">
                <div class="h-full bg-(--stage-accent)" :style="{ width: `${percent}%` }"></div>
              </div>
            </div>

            <p
              v-if="runtime.pointerOutOfRange"
              class="rounded-md border border-(--earned)/50 px-2 py-1 text-xs text-(--earned)"
            >
              {{ $t("settings.memoryDebug.pointerOutOfRange") }}
            </p>

            <dl class="grid grid-cols-2 gap-x-4 gap-y-2 text-xs sm:grid-cols-3">
              <div v-for="item in stateItems" :key="item.label">
                <dt class="text-(--muted)">{{ item.label }}</dt>
                <dd class="mt-0.5 tabular-nums">{{ item.value }}</dd>
              </div>
            </dl>

            <p class="text-xs text-(--muted)">
              {{ $t("settings.memoryDebug.runtimeEffective") }}
            </p>
          </div>
        </GlassSection>

        <!-- ① 存储真源 -->
        <details class="group stage-card" open>
          <summary :class="SUMMARY">
            <ChevronRight :size="15" :class="CHEVRON" />
            <span class="text-sm font-medium">{{ $t("settings.memoryDebug.storeTitle") }}</span>
            <span class="text-xs text-(--muted)">{{ $t("settings.memoryDebug.storeHint") }}</span>
          </summary>
          <div class="space-y-3 border-t border-(--rule) px-4 py-3">
            <div v-for="sec in runtime.sections" :key="sec.key">
              <div class="mb-1 flex flex-wrap items-center gap-2 text-xs">
                <span class="text-(--stage-accent)">{{ sectionLabel(sec.key) }}</span>
                <span class="text-(--muted)">
                  {{
                    sec.limit === 0
                      ? $t("settings.memoryDebug.charsNoLimit", { stored: sec.storedChars })
                      : $t("settings.memoryDebug.charsOf", {
                          stored: sec.storedChars,
                          limit: sec.limit,
                        })
                  }}
                </span>
                <span
                  v-if="sec.truncated"
                  class="rounded border border-(--earned)/60 px-1.5 text-(--earned)"
                >
                  {{ $t("settings.memoryDebug.truncatedTag") }}
                </span>
              </div>
              <pre :class="[PRE, 'max-h-40']">{{ sectionText(sec.key) }}</pre>
            </div>
            <p class="text-xs text-(--muted)">
              {{
                $t("settings.memoryDebug.metaLine", {
                  pointer: runtime.bank.meta.last_processed_global_idx,
                  updated: runtime.bank.meta.updated_at || "—",
                  schema: runtime.bank.schema_version,
                })
              }}
            </p>
          </div>
        </details>

        <!-- ② 注入视图 -->
        <details class="group stage-card">
          <summary :class="SUMMARY">
            <ChevronRight :size="15" :class="CHEVRON" />
            <span class="text-sm font-medium">{{ $t("settings.memoryDebug.injectedTitle") }}</span>
            <span class="text-xs text-(--muted)">
              {{ $t("settings.memoryDebug.injectedHint") }}
            </span>
          </summary>
          <div class="space-y-3 border-t border-(--rule) px-4 py-3">
            <div>
              <p class="mb-1 text-xs text-(--muted)">
                {{ $t("settings.memoryDebug.injectedSystem") }}
              </p>
              <pre :class="[PRE, 'max-h-60']">{{ runtime.injectedSystemText }}</pre>
            </div>
            <div>
              <p class="mb-1 text-xs text-(--muted)">
                {{ $t("settings.memoryDebug.injectedShortTerm") }}
              </p>
              <pre :class="[PRE, 'max-h-40']">{{
                runtime.injectedShortTermText || $t("settings.memoryDebug.injectedShortTermEmpty")
              }}</pre>
            </div>
          </div>
        </details>

        <!-- ③ 真实上下文 -->
        <details class="group stage-card">
          <summary :class="SUMMARY">
            <ChevronRight :size="15" :class="CHEVRON" />
            <span class="text-sm font-medium">{{ $t("settings.memoryDebug.contextTitle") }}</span>
            <span class="text-xs text-(--muted)">
              {{ $t("settings.memoryDebug.contextHint", { n: context.length }) }}
            </span>
          </summary>
          <div class="border-t border-(--rule) px-4 py-3">
            <p v-if="context.length === 0" class="text-sm text-(--muted)">
              {{ $t("settings.memoryDebug.contextEmpty") }}
            </p>
            <ul v-else class="stage-list text-xs">
              <li v-for="(msg, index) in context" :key="index" class="px-3 py-2">
                <div class="mb-1 flex items-center gap-2">
                  <span class="text-(--muted) tabular-nums">{{ index }}</span>
                  <span class="font-semibold" :class="roleClass(msg.role)">{{ msg.role }}</span>
                  <span v-if="msg.tool_call_id" class="truncate text-(--muted)">
                    {{ $t("settings.memoryDebug.toolCallId") }}: {{ msg.tool_call_id }}
                  </span>
                </div>
                <pre
                  v-if="msg.content"
                  class="max-h-60 overflow-y-auto font-mono break-all whitespace-pre-wrap text-(--ink)/85"
                  >{{ msg.content }}</pre>
                <div v-if="msg.tool_calls?.length" class="mt-1">
                  <p class="mb-1 text-(--muted)">{{ $t("settings.memoryDebug.toolCalls") }}</p>
                  <pre :class="[PRE, 'max-h-40']">{{
                    prettyJson(JSON.stringify(msg.tool_calls))
                  }}</pre>
                </div>
              </li>
            </ul>
          </div>
        </details>
      </template>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onActivated, onMounted, ref, watch } from "vue";
import { ChevronRight, RefreshCw } from "@lucide/vue";
import GlassSection from "@/components/ui/GlassSection.vue";
import { useUIStore } from "@/stores/modules/ui/ui";
import { i18n } from "@/locales";
import {
  getMemoryDebugOverview,
  getMemoryRecallSnapshot,
  getRoleMemorySnapshot,
  type GameMemoryBankData,
  type MemoryDebugRole,
  type MemorySectionStat,
  type MemorySystemSnapshot,
  type RoleMemorySnapshot,
} from "@/api/services/memory-debug";

const uiStore = useUIStore();

const overview = ref<Awaited<ReturnType<typeof getMemoryDebugOverview>> | null>(null);
const snapshot = ref<RoleMemorySnapshot | null>(null);
const recallSnapshot = ref<Awaited<ReturnType<typeof getMemoryRecallSnapshot>>>(null);
const recallError = ref("");
const selectedRoleId = ref<number | null>(null);
const loading = ref(false);
const error = ref("");

const SUMMARY =
  "flex cursor-pointer list-none flex-wrap items-center gap-x-2 gap-y-1 px-4 py-3 [&::-webkit-details-marker]:hidden";
const CHEVRON = "shrink-0 text-(--muted) transition-transform duration-200 group-open:rotate-90";
const PRE =
  "overflow-y-auto rounded-lg border border-(--rule) bg-black/25 p-2 font-mono text-xs break-all whitespace-pre-wrap text-(--ink)/85";

const roles = computed<MemoryDebugRole[]>(() => overview.value?.roles ?? []);
const runtime = computed<MemorySystemSnapshot | null>(() => snapshot.value?.runtime ?? null);
const context = computed(() => snapshot.value?.context ?? []);
const remaining = computed(() =>
  runtime.value
    ? Math.max(0, runtime.value.updateInterval - runtime.value.accumulatedVisibleCount)
    : 0,
);
const reached = computed(() => !!runtime.value && remaining.value === 0);
const percent = computed(() => {
  if (!runtime.value || runtime.value.updateInterval === 0) return 0;
  return Math.min(
    100,
    Math.round((runtime.value.accumulatedVisibleCount / runtime.value.updateInterval) * 100),
  );
});

// 状态格子：全部取运行时生效值
const stateItems = computed(() => {
  const r = runtime.value;
  if (!r) return [];
  const t = (key: string, params?: Record<string, unknown>) =>
    params ? i18n.global.t(key, params) : i18n.global.t(key);
  return [
    {
      label: t("settings.memoryDebug.stEnabled"),
      value: t(r.enabled ? "settings.memoryDebug.enabledOn" : "settings.memoryDebug.enabledOff"),
    },
    { label: t("settings.memoryDebug.stAiName"), value: r.aiName || "—" },
    {
      label: t("settings.memoryDebug.stIsUpdating"),
      value: t(r.isUpdating ? "settings.memoryDebug.yes" : "settings.memoryDebug.no"),
    },
    {
      label: t("settings.memoryDebug.stHasPending"),
      value: t(r.hasPending ? "settings.memoryDebug.yes" : "settings.memoryDebug.no"),
    },
    { label: t("settings.memoryDebug.stFailCount"), value: String(r.failCount) },
    {
      label: t("settings.memoryDebug.stCooldown"),
      value:
        r.cooldownRemainingMs > 0
          ? t("settings.memoryDebug.cooldownValue", {
              s: Math.ceil(r.cooldownRemainingMs / 1000),
            })
          : "—",
    },
    { label: t("settings.memoryDebug.stRecentWindow"), value: String(r.recentWindow) },
    {
      label: t("settings.memoryDebug.stPointer"),
      value: `${r.pointerRaw} → ${r.pointerEffective} / ${r.lineCount}`,
    },
    { label: t("settings.memoryDebug.stHistoryRevision"), value: String(r.historyRevision) },
  ];
});

const sectionLabel = (key: MemorySectionStat["key"]) =>
  i18n.global.t(`settings.memoryDebug.section.${key}`);

const sectionText = (key: MemorySectionStat["key"]) => {
  const data = runtime.value?.bank.data as GameMemoryBankData | undefined;
  return data?.[key] ?? "";
};

const roleName = (role: MemoryDebugRole) => role.displayName || `角色 ${role.roleId}`;

const roleClass = (role: string) => {
  switch (role) {
    case "system":
      return "text-(--earned)";
    case "user":
      return "text-(--cool)";
    case "assistant":
      return "text-(--improved)";
    case "tool":
      return "text-(--rose)";
    default:
      return "text-(--muted)";
  }
};

const prettyJson = (raw: string) => {
  if (!raw) return "—";
  try {
    return JSON.stringify(JSON.parse(raw), null, 2);
  } catch {
    return raw;
  }
};

const loadSnapshot = async (roleId: number) => {
  try {
    snapshot.value = await getRoleMemorySnapshot(roleId);
    error.value = "";
  } catch (e) {
    snapshot.value = null;
    error.value = String(e);
  }
};

const selectRole = async (roleId: number) => {
  selectedRoleId.value = roleId;
  await loadSnapshot(roleId);
};

const refreshAll = async () => {
  loading.value = true;
  error.value = "";
  recallSnapshot.value = null;
  recallError.value = "";
  try {
    recallSnapshot.value = await getMemoryRecallSnapshot();
  } catch (error) {
    recallError.value = String(error);
  }
  try {
    const data = await getMemoryDebugOverview();
    overview.value = data;
    // currentRoleId 可能为 null，或已不在列表里（角色离场）——
    // 命中才选中，否则退回第一项，避免详情请求留下空白卡片。
    const ids = data.roles.map((r) => r.roleId);
    const preferred =
      data.currentRoleId !== null && ids.includes(data.currentRoleId)
        ? data.currentRoleId
        : (ids[0] ?? null);
    selectedRoleId.value = preferred;
    if (preferred === null) {
      snapshot.value = null;
    } else {
      await loadSnapshot(preferred);
    }
  } catch (e) {
    overview.value = null;
    snapshot.value = null;
    error.value = String(e);
  } finally {
    loading.value = false;
  }
};

onMounted(refreshAll);
// 设置面板是 v-show + KeepAlive：切走再切回不重跑 setup，靠 activated 补一次。
onActivated(refreshAll);
watch(
  () => uiStore.advanceTab,
  (tab) => {
    if (tab === "memory") void refreshAll();
  },
);
</script>
