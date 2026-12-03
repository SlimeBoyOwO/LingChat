<template>
  <BaseModal :show="show" :title="$t('ui.clockSettings.title')" theme="glass" @close="handleClose">
    <div v-if="state" class="space-y-1">
      <!-- 开启时间感知 -->
      <div class="flex items-center justify-between gap-3 py-2">
        <div class="flex min-w-0 items-center gap-1.5">
          <span class="text-sm text-white/85">{{ $t("ui.clockSettings.timeSenseLabel") }}</span>
          <ToolHelpPopover :text="$t('ui.clockSettings.timeSenseHelp')" />
        </div>
        <Toggle
          class="shrink-0"
          :checked="state.time_sense_enabled"
          @change="(v: boolean) => setDraft('time_sense_enabled', v)"
        />
      </div>

      <div class="h-px bg-white/10"></div>

      <!-- 使用真实时间 -->
      <div class="flex items-center justify-between gap-3 py-2">
        <div class="flex min-w-0 items-center gap-1.5">
          <span class="text-sm text-white/85">{{ $t("ui.clockSettings.useRealLabel") }}</span>
          <ToolHelpPopover :text="$t('ui.clockSettings.useRealHelp')" />
        </div>
        <Toggle
          class="shrink-0"
          :checked="state.use_real_time"
          @change="(v: boolean) => setDraft('use_real_time', v)"
        />
      </div>

      <!-- 时钟设置：真实时间开启时整块置灰 -->
      <div
        class="space-y-2 py-2 transition-opacity duration-200"
        :class="realDisabled ? 'pointer-events-none opacity-40' : ''"
      >
        <div class="flex items-center gap-1.5">
          <span class="text-sm text-white/85">{{ $t("ui.clockSettings.baseLabel") }}</span>
          <ToolHelpPopover :text="$t('ui.clockSettings.baseHelp')" />
        </div>

        <div class="flex items-center gap-1.5 pl-0.5">
          <span class="w-8 shrink-0 text-xs text-white/50">{{
            $t("ui.clockSettings.dateLabel")
          }}</span>
          <input
            v-model.number="fields.year"
            type="number"
            :disabled="realDisabled"
            class="w-16 rounded-md border border-white/15 bg-white/5 px-2 py-1 text-center text-sm text-white outline-none focus:border-white/40"
          />
          <span class="text-white/40">/</span>
          <input
            v-model.number="fields.month"
            type="number"
            :disabled="realDisabled"
            min="1"
            max="12"
            class="w-12 rounded-md border border-white/15 bg-white/5 px-2 py-1 text-center text-sm text-white outline-none focus:border-white/40"
          />
          <span class="text-white/40">/</span>
          <input
            v-model.number="fields.day"
            type="number"
            :disabled="realDisabled"
            min="1"
            max="31"
            class="w-12 rounded-md border border-white/15 bg-white/5 px-2 py-1 text-center text-sm text-white outline-none focus:border-white/40"
          />
        </div>

        <div class="flex items-center gap-1.5 pl-0.5">
          <span class="w-8 shrink-0 text-xs text-white/50">{{
            $t("ui.clockSettings.timeLabel")
          }}</span>
          <input
            v-model.number="fields.hour"
            type="number"
            :disabled="realDisabled"
            min="0"
            max="23"
            class="w-12 rounded-md border border-white/15 bg-white/5 px-2 py-1 text-center text-sm text-white outline-none focus:border-white/40"
          />
          <span class="text-white/40">:</span>
          <input
            v-model.number="fields.minute"
            type="number"
            :disabled="realDisabled"
            min="0"
            max="59"
            class="w-12 rounded-md border border-white/15 bg-white/5 px-2 py-1 text-center text-sm text-white outline-none focus:border-white/40"
          />
          <span class="text-white/40">:</span>
          <input
            v-model.number="fields.second"
            type="number"
            :disabled="realDisabled"
            min="0"
            max="59"
            class="w-12 rounded-md border border-white/15 bg-white/5 px-2 py-1 text-center text-sm text-white outline-none focus:border-white/40"
          />
        </div>
      </div>

      <div class="h-px bg-white/10"></div>

      <!-- 时间是否固定：同样跟随真实时间开关置灰 -->
      <div
        class="flex items-center justify-between gap-3 py-2 transition-opacity duration-200"
        :class="realDisabled ? 'pointer-events-none opacity-40' : ''"
      >
        <div class="flex min-w-0 items-center gap-1.5">
          <span class="text-sm text-white/85">{{ $t("ui.clockSettings.fixedLabel") }}</span>
          <ToolHelpPopover :text="$t('ui.clockSettings.fixedHelp')" />
        </div>
        <Toggle
          class="shrink-0"
          :checked="state.fixed"
          :disabled="realDisabled"
          @change="(v: boolean) => setDraft('fixed', v)"
        />
      </div>
    </div>

    <template #footer />
  </BaseModal>
</template>

<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import BaseModal from "@/components/ui/BaseModal.vue";
import Toggle from "@/components/base/widget/Toggle.vue";
import ToolHelpPopover from "@/components/settings/tools/ToolHelpPopover.vue";
import {
  getGameClock,
  setGameClock,
  type GameClockPatch,
  type GameClockState,
} from "@/api/services/clock";

const props = defineProps<{ show: boolean }>();
const emit = defineEmits<{ close: [] }>();

/** 打开窗口时的原始快照，用于判断关闭时是否有改动。 */
const initial = ref<GameClockState | null>(null);
/** 窗口内的草稿状态，改动先落本地，关闭时再统一提交。 */
const state = ref<GameClockState | null>(null);
const realDisabled = computed(() => state.value?.use_real_time ?? true);

const fields = reactive({ year: 0, month: 1, day: 1, hour: 0, minute: 0, second: 0 });

/** 把后端快照同步到本地展示状态与日期时间输入框。 */
function applyState(s: GameClockState) {
  state.value = { ...s };
  // 真实时间开启时展示「此刻」，避免把启动时刻当成当前时间误导用户。
  const d = new Date(s.use_real_time ? Date.now() : s.base_ms);
  fields.year = d.getFullYear();
  fields.month = d.getMonth() + 1;
  fields.day = d.getDate();
  fields.hour = d.getHours();
  fields.minute = d.getMinutes();
  fields.second = d.getSeconds();
}

/** 修改草稿中的布尔开关（模板事件用，避免 null 收窄问题）。 */
function setDraft(key: "time_sense_enabled" | "use_real_time" | "fixed", value: boolean) {
  if (state.value) state.value[key] = value;
}

/** 由日期时间输入框合成基准时刻。 */
function composeBaseMs(): number {
  return new Date(
    fields.year,
    (fields.month || 1) - 1,
    fields.day || 1,
    fields.hour || 0,
    fields.minute || 0,
    fields.second || 0,
  ).getTime();
}

/** 草稿与打开时快照相比是否有改动。 */
function hasChanges(): boolean {
  const a = initial.value;
  const b = state.value;
  if (!a || !b) return false;
  if (a.time_sense_enabled !== b.time_sense_enabled) return true;
  if (a.use_real_time !== b.use_real_time) return true;
  if (a.fixed !== b.fixed) return true;
  // 自定义模式下才比较基准时刻；按秒比较，避免毫秒精度造成误判。
  return !b.use_real_time && Math.floor(composeBaseMs() / 1000) !== Math.floor(a.base_ms / 1000);
}

/** 关闭：有改动才提交后端（后端据此触发一次时间提醒）。 */
async function handleClose() {
  const b = state.value;
  if (b && hasChanges()) {
    const patch: GameClockPatch = {
      time_sense_enabled: b.time_sense_enabled,
      use_real_time: b.use_real_time,
      fixed: b.fixed,
    };
    if (!b.use_real_time) patch.base_ms = composeBaseMs();
    try {
      await setGameClock(patch);
    } finally {
      emit("close");
    }
  } else {
    emit("close");
  }
}

watch(
  () => props.show,
  async (visible) => {
    if (visible) {
      const s = await getGameClock();
      initial.value = { ...s };
      applyState(s);
    }
  },
);
</script>
