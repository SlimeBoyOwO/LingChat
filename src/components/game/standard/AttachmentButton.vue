<template>
  <div ref="anchorRef" class="relative inline-flex">
    <!-- 弹窗 Teleport 到 body：对话框正文的 overflow 会裁掉向上溢出的内容，#app 上还有 useZoom 的 transform -->
    <Teleport to="body">
      <div
        v-if="open"
        ref="popupRef"
        class="fixed z-[9999] w-72 rounded-xl border border-white/15 bg-gray-900/90 p-3 text-white shadow-xl backdrop-blur-md"
        :style="popupStyle"
      >
        <button
          type="button"
          class="flex w-full cursor-pointer flex-col items-center gap-1.5 rounded-lg border-2 border-dashed px-3 py-5 text-center transition-colors"
          :class="
            dragOver
              ? 'border-cyan-400 bg-cyan-400/10 text-cyan-200'
              : 'border-white/20 text-white/70 hover:border-white/40 hover:bg-white/5'
          "
          @click="pickFiles"
        >
          <Upload :size="22" />
          <span class="text-sm">{{ $t("game.dialog.attachDropHint") }}</span>
          <span class="text-[11px] text-white/40">{{ $t("game.dialog.attachTypes") }}</span>
        </button>
        <ul v-if="attachments.length" class="mt-2 flex flex-col gap-1">
          <li
            v-for="file in attachments"
            :key="file.path"
            class="flex items-center gap-2 rounded-md bg-white/8 px-2 py-1 text-xs"
          >
            <component :is="kindIcon[file.kind]" :size="14" class="shrink-0 text-cyan-300" />
            <span class="min-w-0 flex-1 truncate" :title="file.path">{{ file.name }}</span>
            <button
              type="button"
              class="shrink-0 cursor-pointer text-white/50 transition-colors hover:text-white"
              @click="remove(file.path)"
            >
              <X :size="14" />
            </button>
          </li>
        </ul>
      </div>
    </Teleport>

    <Button
      type="nav"
      icon="paperclip"
      :title="$t('game.dialog.attach')"
      :disabled="disabled"
      :style="attachments.length ? { color: 'var(--accent-color)' } : {}"
      @click="toggle"
    ></Button>
  </div>
</template>

<script setup lang="ts">
import { onUnmounted, ref, watch } from "vue";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { useI18n } from "vue-i18n";
import { FileAudio, FileImage, FileText, Upload, X } from "@lucide/vue";
import { Button } from "../../base";
import {
  ATTACHMENT_EXTENSIONS,
  useChatAttachments,
  type AttachmentKind,
} from "@/composables/chat/useChatInput";

const props = defineProps<{ disabled?: boolean }>();

const { t } = useI18n();
const { attachments, add, remove } = useChatAttachments();
const kindIcon: Record<AttachmentKind, unknown> = {
  image: FileImage,
  audio: FileAudio,
  text: FileText,
};

const open = ref(false);
const dragOver = ref(false);
const anchorRef = ref<HTMLElement | null>(null);
const popupRef = ref<HTMLElement | null>(null);
const popupStyle = ref<Record<string, string>>({});
let unlistenDrop: UnlistenFn | null = null;

function toggle() {
  if (props.disabled) return;
  open.value = !open.value;
}

/** 弹窗贴在按钮正上方 */
function placePopup() {
  const rect = anchorRef.value?.getBoundingClientRect();
  if (!rect) return;
  popupStyle.value = {
    left: `${rect.left + rect.width / 2}px`,
    top: `${rect.top - 8}px`,
    transform: "translate(-50%, -100%)",
  };
}

async function pickFiles() {
  const picked = await openDialog({
    multiple: true,
    filters: [{ name: t("game.dialog.attach"), extensions: ATTACHMENT_EXTENSIONS }],
  });
  if (!picked) return;
  add(Array.isArray(picked) ? picked : [picked]);
}

/** 拖拽坐标是窗口物理像素，换成 CSS 像素后与弹窗矩形比较 */
function overPopup(position: { x: number; y: number }) {
  const rect = popupRef.value?.getBoundingClientRect();
  if (!rect) return false;
  const x = position.x / window.devicePixelRatio;
  const y = position.y / window.devicePixelRatio;
  return x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
}

function onPointerDown(e: PointerEvent) {
  const target = e.target as Node;
  if (popupRef.value?.contains(target) || anchorRef.value?.contains(target)) return;
  open.value = false;
}

// Tauri 原生拖放开启时网页收不到 HTML5 drop，只在弹窗打开期间监听窗口级拖放并按坐标命中
watch(open, async (isOpen) => {
  unlistenDrop?.();
  unlistenDrop = null;
  dragOver.value = false;
  document.removeEventListener("pointerdown", onPointerDown, true);
  if (!isOpen) return;
  placePopup();
  document.addEventListener("pointerdown", onPointerDown, true);
  const stop = await getCurrentWindow().onDragDropEvent((event) => {
    const payload = event.payload;
    if (payload.type === "leave") {
      dragOver.value = false;
      return;
    }
    const hit = overPopup(payload.position);
    if (payload.type === "drop") {
      dragOver.value = false;
      if (hit) add(payload.paths);
    } else {
      dragOver.value = hit;
    }
  });
  if (open.value) unlistenDrop = stop;
  else stop();
});

watch(
  () => props.disabled,
  (disabled) => {
    if (disabled) open.value = false;
  },
);

onUnmounted(() => {
  open.value = false;
  unlistenDrop?.();
  document.removeEventListener("pointerdown", onPointerDown, true);
});
</script>
