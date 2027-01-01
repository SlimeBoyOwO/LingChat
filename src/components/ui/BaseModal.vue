<template>
  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-200 ease-out"
      enter-from-class="opacity-0 scale-100"
      enter-to-class="opacity-100 scale-100"
      leave-active-class="transition duration-150 ease-in"
      leave-from-class="opacity-100 scale-100"
      leave-to-class="opacity-0 scale-100"
    >
      <div v-if="show" class="fixed inset-0 z-9999 flex items-center justify-center p-4">
        <!-- 背景遮罩 -->
        <div
          class="absolute inset-0 backdrop-blur-sm"
          :class="isStage ? 'bg-black/45' : 'bg-slate-900/60'"
          @click="close"
        ></div>

        <!-- 模态框主体 -->
        <div
          class="relative z-10 w-full max-w-md shadow-2xl"
          :class="
            isStage
              ? [
                  'glass-stage rounded-2xl border border-white/12 bg-(--note) p-6 text-(--ink) sm:p-7',
                  { 'glass-stage-light': stageLight },
                ]
              : ['rounded-[2.5rem] p-8', isGlass ? 'glass-effect' : 'bg-white']
          "
        >
          <!-- 标题栏 -->
          <div class="flex items-center justify-between" :class="isStage ? 'mb-5' : 'mb-6'">
            <h3
              class="text-xl tracking-tight"
              :class="
                isStage ? 'font-bold' : ['font-black', isGlass ? 'text-brand' : 'text-slate-800']
              "
            >
              {{ title }}
            </h3>
            <button
              v-if="isStage"
              type="button"
              class="stage-icon-btn"
              :aria-label="$t('common.close')"
              @click="close"
            >
              <X :size="18" />
            </button>
            <button
              v-else
              @click="close"
              class="p-1 transition-colors"
              :class="
                isGlass ? 'text-white/60 hover:text-white' : 'text-slate-400 hover:text-slate-600'
              "
            >
              <span class="text-2xl leading-none font-bold">&times;</span>
            </button>
          </div>

          <!-- 内容区域 -->
          <div :class="isStage ? 'space-y-3' : 'space-y-4'">
            <slot></slot>
          </div>

          <!-- 底部按钮：默认是「确认创建」，需要自定义动作的调用方用 #footer 覆盖 -->
          <div :class="isStage ? 'mt-6' : 'mt-8'">
            <slot name="footer">
              <button
                v-if="isStage"
                type="button"
                class="stage-btn-primary w-full py-2.5"
                @click="$emit('confirm')"
              >
                {{ $t("ui.baseModal.confirmCreate") }}
              </button>
              <button
                v-else
                @click="$emit('confirm')"
                class="w-full rounded-2xl bg-cyan-500 py-4 font-black text-white shadow-lg transition-all hover:bg-cyan-600 active:scale-95"
              >
                {{ $t("ui.baseModal.confirmCreate") }}
              </button>
            </slot>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { X } from "@lucide/vue";

const props = withDefaults(
  defineProps<{
    show: boolean;
    title: string;
    /** light = 白色卡片；glass = 深色毛玻璃；stage = 全屏透明界面配色（日程等） */
    theme?: "light" | "glass" | "stage";
    /** stage 主题下是否用浅色玻璃变量，默认深色 */
    stageLight?: boolean;
  }>(),
  { theme: "light" },
);

const isGlass = computed(() => props.theme === "glass");
const isStage = computed(() => props.theme === "stage");

const emit = defineEmits(["close", "confirm"]);

const close = () => {
  emit("close");
};
</script>
