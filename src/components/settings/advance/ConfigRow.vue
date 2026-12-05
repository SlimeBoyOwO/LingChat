<template>
  <GlassRow :title="label.title" :desc="label.desc" :stack="stack">
    <!-- 控件与开发模式下的键名同列，非整行时统一靠右对齐 -->
    <div class="flex flex-col gap-1.5" :class="stack ? 'items-stretch' : 'items-end'">
      <Toggle v-if="setting.type === 'bool'" :checked="value === 'true'" @change="onToggle" />
      <div v-else-if="options?.length" class="stage-segment">
        <button
          v-for="opt in options"
          :key="opt.value"
          type="button"
          :aria-pressed="value === opt.value"
          @click="emit('update', opt.value)"
        >
          {{ opt.label }}
        </button>
      </div>
      <input
        v-else
        :type="setting.type === 'number' ? 'number' : 'text'"
        :value="value"
        class="stage-field py-2"
        :class="stack ? '' : 'w-28 text-center'"
        :min="limits?.min"
        :max="limits?.max"
        spellcheck="false"
        @change="emit('update', ($event.target as HTMLInputElement).value)"
      />
      <p v-if="isDev" class="font-mono text-[11px] text-(--muted)/60">{{ setting.key }}</p>
    </div>
  </GlassRow>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { Toggle } from "@/components/base";
import GlassRow from "@/components/ui/GlassRow.vue";

/**
 * 配置树中的一项设置：说明末尾的括号拆成副标题；
 * 布尔为开关，有选项时为分段按钮，纯数字为短输入框，其余文本另起一行铺满。
 */
const props = defineProps<{
  setting: { key: string; value: string; type: string; description: string };
  options?: { label: string; value: string }[];
}>();
const emit = defineEmits<{ update: [value: string] }>();

const { t, te } = useI18n();
const isDev = import.meta.env.DEV;
const value = computed(() => String(props.setting.value));

const label = computed(() => {
  // 后端配置树的说明为中文，按键名查界面词条，查不到时回退原文
  const fieldKey = `settings.advanceOther.fields.${props.setting.key}`;
  const text = te(fieldKey) ? t(fieldKey) : props.setting.description;
  const m = text.match(/^(.{2,40}?)\s*[（(]([^（(]+)[）)]$/);
  return m ? { title: m[1], desc: m[2] } : { title: text, desc: undefined };
});

const stack = computed(
  () =>
    props.setting.type === "text" && !props.options?.length && !/^-?\d+(\.\d+)?$/.test(value.value),
);

const limits = computed(() =>
  props.setting.key === "llm.timeout_secs" ? { min: 10, max: 3600 } : undefined,
);

function onToggle(checked: boolean) {
  emit("update", checked ? "true" : "false");
}
</script>
