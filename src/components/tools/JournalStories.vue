<template>
  <section class="journal-stories">
    <header class="mb-3 flex flex-wrap items-center justify-between gap-3">
      <h3 class="story-title">{{ t("nav.adventure") }}</h3>
      <button type="button" class="story-link" @click="emit('characters')">
        <Users :size="15" />
        {{
          t(
            role
              ? "settings.adventure.bond.switchCharacter"
              : "settings.adventure.bond.goCharacter",
          )
        }}
      </button>
    </header>
    <div class="story-tabs flex flex-wrap gap-5">
      <button type="button" :aria-pressed="tab === 'bond'" @click="tab = 'bond'">
        {{ t("ui.affection.bondStories") }}
      </button>
      <button type="button" :aria-pressed="tab === 'standalone'" @click="tab = 'standalone'">
        {{ t("settings.adventure.standalone.title") }}
      </button>
    </div>
    <template v-if="tab === 'bond'">
      <AdventurePanel
        v-if="role?.character_folder"
        :character-folder="role.character_folder"
        @close="emit('close')"
      />
      <p v-else class="py-8 text-(--muted)">{{ t("settings.adventure.bond.noCharacter") }}</p>
    </template>
    <template v-else>
      <p v-if="loading" class="py-8 text-(--muted)">{{ t("settings.shared.loading") }}</p>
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
                t("settings.adventure.standalone.chapterSelect", { chapter: script.intro_chapter })
              }}
            </p>
          </div>
          <button type="button" class="story-link" :disabled="starting" @click="play(script)">
            <Play :size="14" /> {{ t("settings.adventure.standalone.play") }}
          </button>
        </li>
      </ul>
    </template>
    <footer class="mt-5 flex flex-wrap gap-x-6 gap-y-2 border-t border-(--rule) pt-3 text-sm">
      <button type="button" class="story-link" @click="openWorkshop">
        <Birdhouse :size="15" />{{ t("settings.adventure.workshop.enter") }}
      </button>
      <button type="button" class="story-link" @click="openGuide">
        <BookOpen :size="15" />{{ t("settings.adventure.createScript.guide") }}
      </button>
    </footer>
  </section>
</template>

<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { Birdhouse, BookOpen, Play, Users } from "@lucide/vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  getStandaloneScriptList,
  startScript,
  type ScriptSummary,
} from "@/api/services/script-info";
import { useGameStore } from "@/stores/modules/game";
import type { GameRole } from "@/stores/modules/game/state";
import { useUIStore } from "@/stores/modules/ui/ui";
import AdventurePanel from "@/components/settings/pages/Adeventure/AdventurePanel.vue";

defineProps<{ role?: GameRole }>();
const emit = defineEmits<{ close: []; characters: [] }>();
const { t } = useI18n();
const router = useRouter();
const game = useGameStore();
const ui = useUIStore();
const tab = ref<"bond" | "standalone">("bond");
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
async function openWorkshop() {
  await router.push("/workshop");
  ui.showSettings = false;
  emit("close");
}
function openGuide() {
  return openUrl("https://slimeboyowo.github.io/LingBlog/blog/projects/ling-chat/script-guide");
}
</script>

<style scoped>
.story-title {
  font:
    600 clamp(24px, 3.1vw, 42px)/1.2 var(--font-app),
    Georgia,
    "Songti SC",
    SimSun,
    serif;
}
.story-tabs {
  border-bottom: 1px solid var(--rule);
}
.story-tabs button {
  padding: 5px 0 9px;
  color: var(--muted);
  border-bottom: 2px solid transparent;
}
.story-tabs button[aria-pressed="true"] {
  border-color: var(--rose);
  color: var(--rose);
  font-weight: 650;
}
.story-link {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--binding);
}
.story-link:hover {
  text-decoration: underline;
}
</style>
