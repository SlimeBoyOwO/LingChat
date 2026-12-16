<template>
  <div
    class="group stage-card relative flex cursor-pointer flex-col overflow-hidden transition-[border-color,box-shadow,transform] duration-200 hover:-translate-y-0.5 hover:border-white/30"
    :class="{
      'border-(--stage-accent)! shadow-[0_0_0_1px_var(--stage-accent),0_0_14px_color-mix(in_srgb,var(--stage-accent)_35%,transparent)]':
        selected,
    }"
    @click="$emit('select', scene)"
    @contextmenu.prevent="$emit('context-menu', scene, $event)"
  >
    <!-- 编辑按钮（右上角扳手）—— 插件场景只读，不提供编辑与删除 -->
    <template v-if="!scene.source || scene.source === 'game'">
      <button
        class="absolute top-2 right-2 z-10 rounded-lg bg-black/50 p-1.5 text-white/60 opacity-0 transition-all group-hover:opacity-100 hover:bg-black/70 hover:text-white"
        @click.stop="$emit('edit', scene)"
        :title="$t('settings.background.scene.edit')"
      >
        <Wrench :size="16" />
      </button>
      <button
        class="absolute top-2 right-11 z-10 rounded-lg bg-black/50 p-1.5 text-white/60 opacity-0 transition-all group-hover:opacity-100 hover:bg-red-500/70 hover:text-white"
        @click.stop="$emit('delete', scene)"
        :title="$t('settings.background.scene.delete')"
      >
        <Trash2 :size="16" />
      </button>
    </template>
    <!-- 收藏置顶按钮（左上角星星） -->
    <button
      class="absolute top-2 left-2 z-10 rounded-lg bg-black/50 p-1.5 transition-all"
      @click.stop="$emit('toggle-favorite', scene)"
      :title="favored ? $t('settings.background.scene.unfav') : $t('settings.background.scene.fav')"
    >
      <Star
        :size="16"
        :class="favored ? 'fill-amber-400 text-amber-400' : 'text-white/60 hover:text-white'"
      />
    </button>
    <!-- 场景音乐与环境音（左上角，收藏旁） -->
    <button
      class="absolute top-2 left-11 z-10 rounded-lg bg-black/50 p-1.5 text-white/60 opacity-0 transition-all group-hover:opacity-100 hover:bg-black/70 hover:text-white"
      @click.stop="$emit('music', scene)"
      :title="$t('settings.background.scene.music')"
    >
      <Music :size="16" />
    </button>
    <!-- 插件来源标签（右上角） -->
    <PluginTag
      v-if="scene.source && scene.source !== 'game'"
      :source="scene.source"
      class="absolute top-2 right-2 z-10"
    />

    <!-- 背景预览 -->
    <div
      class="relative flex-1 overflow-hidden after:pointer-events-none after:absolute after:inset-0 after:bg-linear-to-b after:from-transparent after:to-black/30"
    >
      <img
        v-if="scene.background"
        :src="convertFileSrc(scene.background)"
        :alt="scene.scene_name"
        class="aspect-video h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
      />
      <div
        v-else
        class="flex aspect-video h-full w-full items-center justify-center bg-black/40 text-white/20"
      >
        <Image :size="48" />
      </div>
    </div>

    <!-- 信息栏 -->
    <div class="relative flex flex-col gap-1 border-t border-(--rule) px-4 py-3 pe-24">
      <div class="flex min-w-0 items-center gap-2">
        <span class="min-w-0 flex-1 truncate text-sm font-medium text-(--ink)">
          {{ scene.scene_name }}
        </span>
        <span
          v-if="binding?.music.length"
          class="flex max-w-[35%] shrink-0 items-center gap-1 text-xs text-purple-200/80"
          :title="musicNames"
        >
          <Music :size="12" class="shrink-0" />
          <span class="truncate">{{ musicNames }}</span>
        </span>
        <span
          v-if="binding?.ambients.length"
          class="flex max-w-[35%] shrink-0 items-center gap-1 text-xs text-teal-200/80"
          :title="ambientNames"
        >
          <Wind :size="12" class="shrink-0" />
          <span class="truncate">{{ ambientNames }}</span>
        </span>
      </div>
      <span v-if="scene.scene_description" class="line-clamp-2 text-xs text-(--muted)">{{
        scene.scene_description
      }}</span>
      <span v-else class="text-xs text-(--earned)/70 italic">{{
        $t("settings.background.scene.noDescription")
      }}</span>
      <!-- 室内外标注：LLM 自动标注一次，点击在 室内 → 室外 → 不确定 间循环 -->
      <button
        type="button"
        class="absolute end-2 bottom-2 rounded-full border border-(--rule) bg-white/5 px-2 py-0.5 text-xs text-(--muted) transition-colors hover:bg-white/10 hover:text-(--ink)"
        :title="$t('settings.background.scene.location.editTitle')"
        @click.stop="cycleLocation"
      >
        <component :is="locationMeta.icon" :size="12" class="mr-1 inline align-[-2px]" />
        {{ $t(`settings.background.scene.location.${currentLocation}`) }}
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, type Component } from "vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { CircleHelp, Home, Image, Music, Star, Trash2, TreePine, Wind, Wrench } from "@lucide/vue";
import { audioLabel, bindingKey, smartMusicConfig } from "@/composables/useSmartMusic";
import PluginTag from "@/components/ui/PluginTag.vue";
import { setSceneLocationType, type SceneInfo, type SceneLocationType } from "@/api/services/scene";

const props = defineProps<{
  scene: SceneInfo;
  /** 是否为当前激活的场景 */
  selected: boolean;
  /** 是否已收藏（收藏场景排在前面） */
  favored: boolean;
}>();

defineEmits<{
  (e: "select", scene: SceneInfo): void;
  (e: "edit", scene: SceneInfo): void;
  (e: "delete", scene: SceneInfo): void;
  (e: "toggle-favorite", scene: SceneInfo): void;
  (e: "context-menu", scene: SceneInfo, event: MouseEvent): void;
  (e: "music", scene: SceneInfo): void;
}>();

const binding = computed(
  () => smartMusicConfig.value.ambience.bindings[bindingKey("scene", props.scene.id)],
);
const musicNames = computed(() => binding.value?.music.map(audioLabel).join("、") ?? "");
const ambientNames = computed(() => binding.value?.ambients.map(audioLabel).join("、") ?? "");

const LOCATION_CYCLE: SceneLocationType[] = ["indoor", "outdoor", "unknown"];
const LOCATION_ICONS: Record<SceneLocationType, Component> = {
  indoor: Home,
  outdoor: TreePine,
  unknown: CircleHelp,
};

const currentLocation = computed<SceneLocationType>(() => props.scene.location_type ?? "unknown");
const locationMeta = computed(() => ({ icon: LOCATION_ICONS[currentLocation.value] }));

/** 点击标注循环切换；乐观更新本地，写后端失败则回退 */
async function cycleLocation(): Promise<void> {
  const prev = currentLocation.value;
  const next = LOCATION_CYCLE[(LOCATION_CYCLE.indexOf(prev) + 1) % LOCATION_CYCLE.length];
  props.scene.location_type = next;
  try {
    await setSceneLocationType(props.scene.id, next);
  } catch (e) {
    props.scene.location_type = prev;
    console.warn("setSceneLocationType 失败:", e);
  }
}
</script>
