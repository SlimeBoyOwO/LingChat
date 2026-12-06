<template>
  <div
    class="journal-stories flex h-full min-h-0 w-full items-center justify-center px-3 pt-2 pb-5 sm:px-6 sm:pt-4 sm:pb-7"
  >
    <JournalBook
      class="max-w-[1240px]"
      glass
      :title="t('nav.adventure')"
      :icon="BookHeart"
      :stamp="BookOpenCheck"
      :progress-label="t('settings.adventurePanel.status.completed')"
      :completed="progressReady ? adventures.completedCount : 0"
      :total="progressReady ? adventures.currentCharacterAdventures.length : 0"
      :page-label="
        tab === 'bond' ? t('ui.affection.bondStories') : t('settings.adventure.standalone.title')
      "
    >
      <template #index>
        <div class="my-2 flex flex-wrap items-center justify-between gap-2 md:mb-4">
          <strong v-if="role" class="truncate text-sm" :title="role.roleName">{{
            role.roleName
          }}</strong>
          <button type="button" :class="linkClass" @click="emit('characters')">
            <Users :size="15" />
            {{
              t(
                role
                  ? "settings.adventure.bond.switchCharacter"
                  : "settings.adventure.bond.goCharacter",
              )
            }}
          </button>
        </div>
        <slot name="mood" />
        <nav
          class="story-tabs flex gap-1 border-t border-(--rule) pt-2 md:flex-col max-md:landscape:flex-col"
          :aria-label="t('nav.adventure')"
        >
          <button
            type="button"
            :class="tabClass"
            :aria-pressed="tab === 'bond'"
            @click="tab = 'bond'"
          >
            <BookHeart :size="15" />{{ t("ui.affection.bondStories") }}
          </button>
          <button
            type="button"
            :class="tabClass"
            :aria-pressed="tab === 'standalone'"
            @click="tab = 'standalone'"
          >
            <ScrollText :size="15" />{{ t("settings.adventure.standalone.title") }}
          </button>
        </nav>
      </template>
      <AdventurePanel
        v-if="tab === 'bond' && role?.character_folder"
        :character-folder="role.character_folder"
        @close="emit('close')"
      />
      <template v-else>
        <header
          class="mx-4 flex shrink-0 items-center gap-2 border-b border-(--rule) py-3 md:mx-7 md:pt-6"
        >
          <component
            :is="tab === 'bond' ? BookHeart : ScrollText"
            :size="20"
            class="text-(--rose)"
          />
          <h3 class="font-journal text-lg font-bold md:text-2xl">
            {{
              t(tab === "bond" ? "ui.affection.bondStories" : "settings.adventure.standalone.title")
            }}
          </h3>
        </header>
        <div
          class="journal-rules min-h-0 flex-1 scrollbar-thin [scrollbar-color:var(--thumb)_transparent] overflow-y-auto px-4 py-3 md:px-7"
        >
          <p v-if="tab === 'bond'" class="py-8 text-(--muted)">
            {{ t("settings.adventure.bond.noCharacter") }}
          </p>
          <p v-else-if="loading" class="py-8 text-(--muted)">{{ t("settings.shared.loading") }}</p>
          <p v-else-if="!scripts.length" class="py-8 text-(--muted)">
            {{ t("settings.adventure.standalone.empty") }}
          </p>
          <ul v-else class="divide-y divide-(--rule)">
            <li
              v-for="script in scripts"
              :key="script.script_name"
              class="flex flex-wrap items-center gap-3 py-4"
            >
              <div class="min-w-0 flex-1">
                <h4 class="font-semibold">{{ script.script_name }}</h4>
                <p class="mt-1 text-sm text-(--muted)">
                  {{ script.description || t("settings.adventure.standalone.noDesc") }}
                </p>
                <p v-if="script.intro_chapter" class="mt-1 text-xs text-(--muted)">
                  {{
                    t("settings.adventure.standalone.chapterSelect", {
                      chapter: script.intro_chapter,
                    })
                  }}
                </p>
              </div>
              <button type="button" :class="linkClass" :disabled="starting" @click="play(script)">
                <Play :size="14" />{{ t("settings.adventure.standalone.play") }}
              </button>
            </li>
          </ul>
        </div>
      </template>
      <footer
        class="flex shrink-0 flex-wrap gap-x-6 gap-y-1 border-t border-(--rule) px-4 py-2 text-xs md:px-7 md:py-3"
      >
        <button type="button" :class="linkClass" @click="openWorkshop">
          <Birdhouse :size="15" />{{ t("settings.adventure.workshop.enter") }}
        </button>
        <button type="button" :class="linkClass" @click="openScriptEditor">
          <PencilLine :size="15" />{{ t("settings.adventure.createScript.openEditor") }}
        </button>
        <button type="button" :class="linkClass" @click="openGuide">
          <BookOpen :size="15" />{{ t("settings.adventure.createScript.guide") }}
        </button>
      </footer>
    </JournalBook>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  Birdhouse,
  BookHeart,
  BookOpen,
  BookOpenCheck,
  PencilLine,
  Play,
  ScrollText,
  Users,
} from "@lucide/vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  getStandaloneScriptList,
  startScript,
  type ScriptSummary,
} from "@/api/services/script-info";
import { useGameStore } from "@/stores/modules/game";
import type { GameRole } from "@/stores/modules/game/state";
import { useUIStore } from "@/stores/modules/ui/ui";
import JournalBook from "@/components/ui/JournalBook.vue";
import { useAdventureStore } from "@/stores/modules/adventure";
import AdventurePanel from "@/components/settings/pages/Adeventure/AdventurePanel.vue";

const props = defineProps<{ role?: GameRole }>();
const emit = defineEmits<{ close: []; characters: [] }>();
const { t } = useI18n();
const router = useRouter();
const game = useGameStore();
const adventures = useAdventureStore();
const progressReady = computed(
  () =>
    !!props.role?.character_folder &&
    adventures.loadedCharacterFolder === props.role.character_folder,
);
const ui = useUIStore();
const tab = ref<"bond" | "standalone">("bond");
const tabClass =
  "inline-flex items-center gap-2 rounded-r-sm border-l-2 border-transparent px-2.5 py-2 text-left text-sm text-(--muted) hover:text-(--rose) aria-pressed:border-(--rose) aria-pressed:bg-(--slip) aria-pressed:font-semibold aria-pressed:text-(--rose)";
const linkClass = "inline-flex items-center gap-[6px] text-(--accent-color) hover:underline";
const scripts = ref<ScriptSummary[]>([]);
const loading = ref(true);
const starting = ref(false);
onMounted(async () => {
  try {
    scripts.value = await getStandaloneScriptList();
  } catch (error) {
    console.error("获取独立剧本列表失败:", error);
  } finally {
    loading.value = false;
  }
});
async function play(script: ScriptSummary) {
  if (starting.value) return;
  if (game.runningScript) {
    emit("close");
    ui.showNotification({
      type: "warning",
      title: t("settings.adventure.lock.title"),
      message: t("settings.adventure.lock.running"),
      skipTipsCheck: true,
    });
    return;
  }
  starting.value = true;
  try {
    await router.push("/chat");
    game.enterStoryMode(script.script_name);
    await startScript(script.script_name);
    ui.showSettings = false;
    emit("close");
  } catch (error) {
    game.exitStoryMode();
    emit("close");
    ui.showNotification({
      type: "error",
      title: t("settings.adventure.lock.title"),
      message: typeof error === "string" ? error : t("settings.adventure.lock.running"),
      skipTipsCheck: true,
    });
  } finally {
    starting.value = false;
  }
}
function openWorkshop() {
  // 创意工坊已回到设置页，切到对应标签并打开设置面板
  ui.setSettingsTab("workshop");
  ui.showSettings = true;
  emit("close");
}
function openScriptEditor() {
  ui.showSettings = false;
  emit("close");
  router.push("/script-editor");
}
function openGuide() {
  return openUrl("https://slimeboyowo.github.io/LingBlog/blog/projects/ling-chat/script-guide");
}
</script>
