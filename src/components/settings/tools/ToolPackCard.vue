<template>
  <section>
    <div
      class="flex cursor-pointer items-center gap-3 px-4 py-3.5 transition-colors select-none hover:bg-white/5 md:px-5"
      role="button"
      tabindex="0"
      :aria-expanded="expanded"
      :aria-label="$t('ui.toolCalls.' + (expanded ? 'collapse' : 'expand')) + ' ' + title"
      @click="$emit('toggle-expand')"
      @keydown.enter.prevent="$emit('toggle-expand')"
      @keydown.space.prevent="$emit('toggle-expand')"
    >
      <div class="min-w-0 flex-1">
        <p class="flex min-w-0 items-center gap-1.5 text-sm font-medium text-(--ink)">
          <TriangleAlert v-if="dangerous" :size="14" class="shrink-0 text-(--earned)" />
          <span class="truncate">{{ title }}</span>
          <span class="shrink-0 text-xs font-normal text-(--muted) tabular-nums">
            {{ $t("ui.toolCalls.enabledCount", { enabled: enabledCount, total: tools.length }) }}
          </span>
        </p>
        <p v-if="help" class="mt-1 text-xs leading-relaxed text-(--muted)">{{ help }}</p>
      </div>

      <button
        v-if="hasSettings"
        type="button"
        class="stage-icon-btn"
        :aria-label="$t('ui.toolCalls.settingsFor', { name: title })"
        @click.stop="$emit('open-settings')"
      >
        <Settings2 :size="16" />
      </button>

      <input
        type="checkbox"
        class="size-4 shrink-0 cursor-pointer accent-(--stage-accent) disabled:cursor-not-allowed disabled:opacity-40"
        :checked="allChecked"
        :indeterminate="partiallyChecked"
        :disabled="!supported || tools.length === 0"
        :aria-label="$t('ui.toolCalls.togglePackage', { name: title })"
        @click.stop
        @change="onPackageChange"
      />

      <ChevronDown
        :size="16"
        class="pack-arrow shrink-0 text-(--muted) transition-transform duration-200"
        :class="{ 'rotate-180': expanded }"
        aria-hidden="true"
      />
    </div>

    <div
      class="pack-body grid transition-[grid-template-rows] duration-200 ease-out"
      :class="expanded ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]'"
    >
      <div class="min-h-0 overflow-hidden">
        <div class="space-y-2 border-t border-(--rule) px-4 py-3 md:px-5">
          <p
            v-if="dangerous"
            class="rounded-lg border border-(--earned)/40 bg-(--earned)/10 px-3 py-2 text-xs leading-relaxed text-(--earned)"
          >
            {{ $t("ui.toolCalls.dangerPackWarning") }}
          </p>
          <p v-if="group === 'file_ops'" class="text-xs leading-relaxed text-(--muted)">
            {{ $t(`ui.toolCalls.fileAccessByMode.${accessMode}`) }}
          </p>
          <p v-if="group === 'command'" class="text-xs leading-relaxed text-(--muted)">
            {{ $t(`ui.toolCalls.commandAccessByMode.${accessMode}`) }}
          </p>
          <p
            v-if="group === 'command' && !supported"
            class="rounded-lg bg-(--earned)/10 px-3 py-2 text-xs text-(--earned)"
          >
            {{ $t("ui.toolCalls.commandWindowsOnly") }}
          </p>
          <p v-if="group === 'media'" class="text-xs leading-relaxed text-(--muted)">
            {{ $t("ui.toolCalls.mediaTwoLayerHint") }}
          </p>

          <div class="-mx-2 grid gap-0.5 sm:grid-cols-2">
            <label
              v-for="tool in tools"
              :key="tool.name"
              class="flex items-start gap-2.5 rounded-lg px-2 py-1.5 transition-colors"
              :class="
                supported ? 'cursor-pointer hover:bg-white/5' : 'cursor-not-allowed opacity-50'
              "
            >
              <input
                type="checkbox"
                class="mt-0.5 size-4 shrink-0 cursor-[inherit] accent-(--stage-accent)"
                :checked="tool.checked"
                :disabled="!supported"
                @change="onToolChange(tool.name, $event)"
              />
              <span class="min-w-0">
                <span class="block text-sm text-(--ink)">
                  <template
                    v-for="(part, index) in highlight(toolDisplayName(tool.name))"
                    :key="index"
                  >
                    <span :class="part.hit ? 'rounded bg-(--stage-accent)/30' : ''">{{
                      part.text
                    }}</span>
                  </template>
                </span>
                <span
                  v-if="toolDescription(tool.name)"
                  class="mt-0.5 block text-xs leading-relaxed text-(--muted)"
                >
                  {{ toolDescription(tool.name) }}
                </span>
              </span>
            </label>
          </div>

          <div class="flex justify-end border-t border-(--rule) pt-2">
            <button
              type="button"
              class="stage-btn border-transparent px-2 py-1 text-xs"
              @click.stop="$emit('reset')"
            >
              <RotateCcw :size="13" />
              {{ $t("ui.toolCalls.resetPackage") }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { ChevronDown, RotateCcw, Settings2, TriangleAlert } from "@lucide/vue";
import {
  toolDescription,
  toolDisplayName,
  type ToolAccessMode,
} from "@/api/services/tool-settings";

interface ToolRow {
  name: string;
  checked: boolean;
}

const props = defineProps<{
  group: string;
  title: string;
  help: string;
  tools: ToolRow[];
  supported: boolean;
  expanded: boolean;
  dangerous: boolean;
  hasSettings: boolean;
  accessMode: ToolAccessMode;
  query: string;
}>();

const emit = defineEmits<{
  "toggle-expand": [];
  "toggle-package": [enabled: boolean];
  "toggle-tool": [tool: string, enabled: boolean];
  "open-settings": [];
  reset: [];
}>();

const enabledCount = computed(() => props.tools.filter((tool) => tool.checked).length);
const allChecked = computed(
  () => props.tools.length > 0 && enabledCount.value === props.tools.length,
);
const partiallyChecked = computed(() => enabledCount.value > 0 && !allChecked.value);

function onPackageChange(event: Event) {
  emit("toggle-package", (event.target as HTMLInputElement).checked);
}

function onToolChange(tool: string, event: Event) {
  emit("toggle-tool", tool, (event.target as HTMLInputElement).checked);
}

interface TextPart {
  text: string;
  hit: boolean;
}

/** 把命中的搜索片段切成可高亮的小段，避免用 v-html。 */
function highlight(text: string): TextPart[] {
  const query = props.query.trim().toLowerCase();
  if (!query) return [{ text, hit: false }];
  const lower = text.toLowerCase();
  const parts: TextPart[] = [];
  let cursor = 0;
  let index = lower.indexOf(query);
  while (index !== -1) {
    if (index > cursor) parts.push({ text: text.slice(cursor, index), hit: false });
    parts.push({ text: text.slice(index, index + query.length), hit: true });
    cursor = index + query.length;
    index = lower.indexOf(query, cursor);
  }
  if (cursor < text.length) parts.push({ text: text.slice(cursor), hit: false });
  return parts;
}
</script>

<style scoped>
@media (prefers-reduced-motion: reduce) {
  .pack-body,
  .pack-arrow {
    transition-duration: 0.01ms !important;
  }
}
</style>
