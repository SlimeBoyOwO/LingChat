<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="min-h-0 flex-1 space-y-2 overflow-y-auto px-3 pt-1 pb-3 text-[0.72rem]">
      <section class="rounded-lg border border-white/8">
        <button :class="foldHeader" @click="toggle('subjects')">
          <ChevronRight :size="12" :class="foldIcon('subjects')" />
          {{ $t("game.director.photo.subjects") }}
          <span class="ml-auto text-white/35">
            {{ store.photoSelected.length }} / {{ store.photoSubjects.length }}
          </span>
        </button>
        <div v-if="folds.subjects" class="px-2 pb-2">
          <div class="mb-1.5 flex items-center text-[0.64rem] text-white/35">
            <span>{{
              $t(
                isNovelAi
                  ? "game.director.photo.subjectsHint"
                  : "game.director.photo.descriptionSubjectsHint",
              )
            }}</span>
            <button
              class="ml-auto rounded-md p-1 text-white/45 transition-colors hover:bg-white/8 hover:text-white/80"
              @click="store.loadPhotoSubjects()"
            >
              <RefreshCw :size="11" />
            </button>
          </div>
          <p v-if="store.photoSubjects.length === 0" class="text-[0.68rem] text-white/30">
            {{ $t("game.director.photo.noSubjects") }}
          </p>
          <div v-else class="flex flex-wrap gap-2">
            <label
              v-for="subject in store.photoSubjects"
              :key="subject.role_id"
              class="flex cursor-pointer items-center gap-1.5 rounded-lg border px-2 py-1 transition-colors"
              :class="
                store.photoSelected.includes(subject.role_id)
                  ? 'border-brand/50 bg-brand/10 text-white/90'
                  : 'border-white/10 text-white/50 hover:bg-white/5'
              "
            >
              <input
                v-model="store.photoSelected"
                type="checkbox"
                class="hidden"
                :value="subject.role_id"
              />
              <img
                v-if="subject.avatar"
                :src="convertFileSrc(subject.avatar)"
                class="h-6 w-6 rounded-full bg-black/30 object-cover object-top"
              />
              <span>{{ subject.name }}</span>
            </label>
          </div>
        </div>
      </section>

      <section class="rounded-lg border border-white/8">
        <button :class="foldHeader" @click="toggle('extra')">
          <ChevronRight :size="12" :class="foldIcon('extra')" />
          {{ $t("game.director.photo.extra") }}
          <span class="ml-2 min-w-0 flex-1 truncate text-right text-white/35">
            {{ folds.extra ? "" : store.photoExtra }}
          </span>
        </button>
        <div v-if="folds.extra" class="px-2 pb-2">
          <textarea
            v-model="store.photoExtra"
            rows="2"
            class="w-full resize-none rounded-lg border border-white/10 bg-black/25 px-2 py-1.5 text-white/85 outline-none placeholder:text-white/25 focus:border-white/25"
            :placeholder="$t('game.director.photo.extraPlaceholder')"
          ></textarea>
        </div>
      </section>

      <section v-if="photoFormat" class="rounded-lg border border-white/8">
        <button :class="foldHeader" @click="toggle('prompt')">
          <ChevronRight :size="12" :class="foldIcon('prompt')" />
          {{ $t(isNovelAi ? "game.director.photo.tags" : "imageGeneration.prompt") }}
          <span v-if="isNovelAi || !photoPrompt" class="ml-auto text-white/35">
            {{
              isNovelAi && tagCount
                ? $t("game.director.photo.tagCount", { n: tagCount })
                : $t("game.director.photo.noTags")
            }}
          </span>
        </button>
        <div v-if="folds.prompt" class="space-y-1.5 px-2 pb-2">
          <template v-if="isNovelAi">
            <p class="text-[0.64rem] text-white/35">{{ $t("game.director.photo.sceneTags") }}</p>
            <textarea
              v-model="store.photoTags.scene"
              rows="4"
              spellcheck="false"
              :class="[promptArea, 'font-mono']"
              :placeholder="$t('game.director.photo.tagsPlaceholder')"
            ></textarea>
            <template v-for="character in store.photoTags.characters" :key="character.role_id">
              <p class="text-[0.64rem] text-white/35">
                {{ $t("game.director.photo.characterTags", { name: character.name }) }}
              </p>
              <textarea
                v-model="character.tags"
                rows="3"
                spellcheck="false"
                :class="[promptArea, 'font-mono']"
              ></textarea>
            </template>
          </template>
          <textarea
            v-else
            v-model="store.photoDescription"
            rows="5"
            :class="promptArea"
            :aria-label="$t('imageGeneration.prompt')"
            :placeholder="$t('imageGeneration.promptHint')"
          ></textarea>
        </div>
      </section>

      <div class="grid grid-cols-3 gap-1.5 pt-1">
        <button
          class="inline-flex items-center justify-center gap-1 rounded-lg border border-white/12 py-1.5 text-white/75 transition-colors hover:bg-white/8 disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="photoBlocked || !store.available || !photoFormat"
          @click="compose()"
        >
          <Sparkles :size="12" :class="{ 'animate-pulse': store.photoBusy === 'compose' }" />
          {{
            store.photoBusy === "compose"
              ? $t("game.director.photo.composing")
              : $t("game.director.photo.compose")
          }}
        </button>
        <button
          class="inline-flex items-center justify-center gap-1 rounded-lg border border-white/12 py-1.5 text-white/75 transition-colors hover:bg-white/8 disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="photoBlocked || !photoPrompt"
          :title="photoPrompt ? '' : $t('game.director.photo.noTags')"
          @click="shoot()"
        >
          <Camera :size="12" :class="{ 'animate-pulse': store.photoBusy === 'shoot' }" />
          {{
            store.photoBusy === "shoot"
              ? $t("game.director.photo.shooting")
              : $t("game.director.photo.shoot")
          }}
        </button>
        <button
          class="bg-brand/80 hover:bg-brand inline-flex items-center justify-center gap-1 rounded-lg py-1.5 text-white transition-colors disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="photoBlocked || !store.available || !photoFormat"
          @click="composeAndShoot()"
        >
          <Wand2 :size="12" />
          {{ $t("game.director.photo.composeAndShoot") }}
        </button>
      </div>

      <p v-if="providers.data && !photoFormat" class="text-[0.68rem] text-white/45">
        {{
          $t(
            providers.active
              ? "game.director.photo.unsupportedProvider"
              : "imageGeneration.noProvider",
          )
        }}
      </p>
      <p v-if="store.photoError" class="text-[0.68rem] break-all text-red-300/90">
        {{ store.photoError }}
      </p>

      <section v-if="store.photoPreview || stage" class="space-y-1.5">
        <div class="relative overflow-hidden rounded-lg border border-white/10">
          <img
            v-if="store.photoPreview"
            :src="store.photoPreview"
            class="block w-full transition-[filter] duration-500"
            :class="stage ? 'blur-sm brightness-50' : 'cursor-zoom-in'"
            :alt="$t('game.director.photo.preview')"
            @click="stage || (viewing = true)"
          />
          <div v-else class="aspect-[3/2] w-full bg-white/[0.03]"></div>
          <div
            v-if="stage"
            class="absolute inset-0 flex flex-col items-center justify-center gap-2 text-white/80"
          >
            <div
              class="photo-shimmer absolute inset-0 bg-gradient-to-r from-transparent via-white/10 to-transparent"
            ></div>
            <component
              :is="stage === 'compose' ? Sparkles : Brush"
              :size="18"
              :class="stage === 'compose' ? 'animate-pulse' : 'animate-bounce'"
            />
            <span class="tracking-widest">
              {{
                stage === "compose"
                  ? $t("game.director.photo.composing")
                  : $t("game.director.photo.drawing")
              }}
            </span>
          </div>
        </div>
        <template v-if="store.photoPreview && !stage">
          <input
            v-model="store.photoTitle"
            maxlength="64"
            :disabled="store.photoSaved"
            class="w-full rounded-lg border border-white/10 bg-black/25 px-2 py-1.5 text-white/85 outline-none placeholder:text-white/30 focus:border-white/25 disabled:opacity-60"
            :placeholder="defaultTitle || $t('game.director.photo.titlePlaceholder')"
          />
          <div class="flex gap-2">
            <button
              class="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border py-1.5 transition-colors disabled:cursor-not-allowed"
              :class="
                store.photoSaved
                  ? 'border-brand/40 text-brand'
                  : 'border-white/12 text-white/75 hover:bg-white/8'
              "
              :disabled="!!store.photoBusy || store.photoSaved"
              @click="store.savePhoto()"
            >
              <Heart :size="12" :class="{ 'fill-current': store.photoSaved }" />
              {{
                store.photoSaved ? $t("game.director.photo.saved") : $t("game.director.photo.save")
              }}
            </button>
            <button
              class="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-white/12 py-1.5 text-white/60 transition-colors hover:bg-white/8 disabled:cursor-not-allowed disabled:opacity-40"
              :disabled="!!store.photoBusy"
              @click="store.discardPhoto()"
            >
              <Trash2 :size="12" />
              {{ $t("game.director.photo.discard") }}
            </button>
          </div>
        </template>
        <PhotoLightbox :src="viewing ? store.photoPreview : ''" @close="viewing = false" />
      </section>

      <section class="rounded-lg border border-white/8">
        <button
          class="flex w-full items-center gap-1.5 px-2 py-1.5 text-[0.66rem] text-white/50 hover:text-white/75"
          @click="toggleSettings"
        >
          <Settings2 :size="12" />
          {{ $t("game.director.photo.settings") }}
          <ChevronDown
            :size="12"
            class="ml-auto transition-transform"
            :class="{ 'rotate-180': showSettings }"
          />
        </button>
        <div v-if="showSettings && photo" class="space-y-2 px-2 pb-2">
          <label v-if="isNovelAi" class="block">
            <span class="text-[0.64rem] text-white/40">{{
              $t("game.director.photo.prefixTags")
            }}</span>
            <textarea
              v-model="photo.prefix_tags"
              rows="4"
              spellcheck="false"
              class="mt-0.5 w-full resize-y rounded-md border border-white/10 bg-black/25 px-2 py-1 font-mono text-[0.64rem] text-white/75 outline-none focus:border-white/25"
              @change="save"
            ></textarea>
          </label>
          <div v-if="isNovelAi">
            <div class="flex items-center text-[0.64rem] text-white/40">
              <span>{{ $t("game.director.photo.resolution") }}</span>
              <span class="ml-auto font-mono text-white/60"
                >{{ photo.width }} × {{ photo.height }}</span
              >
            </div>
            <div class="mt-0.5 flex gap-1.5">
              <select
                :value="sizeGroup"
                class="flex-1 rounded-md border border-white/10 bg-black/25 px-1 py-1 text-white/80 outline-none"
                @change="pickGroup(($event.target as HTMLSelectElement).value)"
              >
                <option v-for="group in SIZE_GROUPS" :key="group.key" :value="group.key">
                  {{ $t(`game.director.photo.sizeGroups.${group.key}`) }}
                </option>
              </select>
              <button
                v-for="(size, index) in currentGroup.sizes"
                :key="index"
                class="flex w-9 items-center justify-center rounded-md border transition-colors"
                :class="
                  photo.width === size[0] && photo.height === size[1]
                    ? 'border-white/30 bg-white/12 text-white/90'
                    : 'border-white/10 text-white/45 hover:bg-white/6'
                "
                :title="`${size[0]} × ${size[1]}`"
                @click="pickSize(size)"
              >
                <span
                  class="block rounded-[2px] border border-current"
                  :style="{ width: `${size[0] / 96}px`, height: `${size[1] / 96}px` }"
                ></span>
              </button>
            </div>
          </div>
          <DirectorCodexPhotoSettings
            v-else-if="isCodex && codexPhoto"
            :settings="codexPhoto"
            :model="providers.active?.settings.model ?? ''"
            :disabled="photoBlocked"
            @change="saveCodexSettings"
          />
          <label class="block">
            <span class="text-[0.64rem] text-white/40">{{
              $t("game.director.photo.recentWindow")
            }}</span>
            <input
              v-model.number="photo.recent_window"
              type="number"
              min="5"
              max="100"
              step="1"
              class="mt-0.5 w-24 rounded-md border border-white/10 bg-black/25 px-2 py-1 text-white/80 outline-none focus:border-white/25"
              @change="save"
            />
          </label>
          <label v-if="isNovelAi" class="flex items-center gap-2 text-white/70">
            <input v-model="photo.use_references" type="checkbox" @change="save" />
            {{ $t("game.director.photo.useReferences") }}
          </label>
          <label v-else-if="isCodex" class="flex items-center gap-2 text-white/70">
            <input
              v-model="photo.use_codex_references"
              type="checkbox"
              :disabled="photoBlocked"
              @change="saveCodexReferences"
            />
            {{ $t("game.director.photo.useCodexReferences") }}
          </label>
          <p
            v-if="isCodex && photo.use_codex_references && store.photoSelected.length && !hasSelectedPortrait"
            class="text-[0.62rem] text-white/45"
          >
            {{ $t("game.director.photo.noSelectedPortrait") }}
          </p>
          <label class="flex items-center gap-2 text-white/70">
            <input v-model="photo.use_screenshot" type="checkbox" @change="save" />
            {{ $t("game.director.photo.useScreenshot") }}
          </label>
          <div v-if="photo.use_references && novelai" class="grid grid-cols-3 gap-2">
            <label class="block">
              <span class="text-[0.64rem] text-white/40">{{
                $t("imageGeneration.referenceType")
              }}</span>
              <select
                :value="novelai.reference_type"
                class="mt-0.5 w-full rounded-md border border-white/10 bg-black/25 px-1 py-1 text-white/80 outline-none"
                @change="
                  saveReferences({
                    reference_type: ($event.target as HTMLSelectElement)
                      .value as NovelAiSettings['reference_type'],
                  })
                "
              >
                <option value="character&style">
                  {{ $t("imageGeneration.referenceCharacterStyle") }}
                </option>
                <option value="character">{{ $t("imageGeneration.referenceCharacter") }}</option>
              </select>
            </label>
            <label class="block">
              <span class="text-[0.64rem] text-white/40">{{
                $t("imageGeneration.referenceStrength")
              }}</span>
              <input
                :value="novelai.reference_strength"
                type="number"
                min="0"
                max="5"
                step="0.05"
                class="mt-0.5 w-full rounded-md border border-white/10 bg-black/25 px-2 py-1 text-white/80 outline-none focus:border-white/25"
                @change="
                  saveReferences({
                    reference_strength: ($event.target as HTMLInputElement).valueAsNumber,
                  })
                "
              />
            </label>
            <label class="block">
              <span class="text-[0.64rem] text-white/40">{{
                $t("imageGeneration.referenceFidelity")
              }}</span>
              <input
                :value="novelai.reference_fidelity"
                type="number"
                min="0"
                max="1"
                step="0.05"
                class="mt-0.5 w-full rounded-md border border-white/10 bg-black/25 px-2 py-1 text-white/80 outline-none focus:border-white/25"
                @change="
                  saveReferences({
                    reference_fidelity: ($event.target as HTMLInputElement).valueAsNumber,
                  })
                "
              />
            </label>
          </div>
          <p v-if="photoFormat" class="text-[0.62rem] leading-relaxed text-white/30">
            {{
              $t(
                isNovelAi
                  ? "game.director.photo.settingsHint"
                  : isCodex
                    ? "imageGeneration.codexPhoto.hint"
                    : "game.director.photo.descriptionSettingsHint",
              )
            }}
          </p>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, ref } from "vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  Brush,
  Camera,
  ChevronDown,
  ChevronRight,
  Heart,
  RefreshCw,
  Settings2,
  Sparkles,
  Trash2,
  Wand2,
} from "@lucide/vue";
import { useDirectorStore } from "@/stores/modules/director";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import { useGameStore } from "@/stores/modules/game";
import { photoScreenshotEnabled, type PhotoPrompt } from "@/api/services/director";
import DirectorCodexPhotoSettings from "./DirectorCodexPhotoSettings.vue";
import PhotoLightbox from "./PhotoLightbox.vue";
import type {
  CodexPhotographySettings,
  PhotographySettings,
  NovelAiSettings,
} from "@/api/services/image-generation";

const store = useDirectorStore();
const providers = useImageProvidersStore();
const gameStore = useGameStore();
const showSettings = ref(false);
const viewing = ref(false);
const focusing = ref(false);
const savingCodexSettings = ref(false);
const photoBlocked = computed(
  () => !!store.photoBusy || focusing.value || savingCodexSettings.value,
);
const photoFormat = computed<PhotoPrompt["format"] | null>(() => {
  const settings = providers.active?.settings;
  if (settings?.provider === "novelai") return "tags";
  if (
    settings?.provider === "codex" ||
    (settings?.provider === "openai-compatible" && /^(gpt|chatgpt)-image-/.test(settings.model))
  ) {
    return "description";
  }
  return null;
});
const isNovelAi = computed(() => photoFormat.value === "tags");
const isCodex = computed(() => providers.active?.settings.provider === "codex");
const hasSelectedPortrait = computed(() =>
  store.photoSubjects.some((subject) => subject.avatar && store.photoSelected.includes(subject.role_id)),
);
const photoPrompt = computed<PhotoPrompt | null>(() => {
  if (isNovelAi.value && store.hasPhotoTags) return { format: "tags", ...store.photoTags };
  if (photoFormat.value === "description" && store.photoDescription.trim()) {
    return { format: "description", description: store.photoDescription };
  }
  return null;
});

/** 预览区的进度：构图中 / 绘图中。 */
const stage = computed(() =>
  store.photoBusy === "compose" || store.photoBusy === "shoot" ? store.photoBusy : "",
);

/** 快门：白闪 + 合成的机械快门声。 */
function shutter() {
  const flash = document.createElement("div");
  flash.style.cssText = "position:fixed;inset:0;z-index:3000;background:#fff;pointer-events:none;";
  document.body.appendChild(flash);
  flash.animate([{ opacity: 0.85 }, { opacity: 0 }], {
    duration: 450,
    easing: "ease-out",
  }).onfinish = () => flash.remove();
  try {
    const ctx = new AudioContext();
    const click = (at: number, freq: number) => {
      const buffer = ctx.createBuffer(1, Math.floor(ctx.sampleRate * 0.04), ctx.sampleRate);
      const data = buffer.getChannelData(0);
      for (let i = 0; i < data.length; i++) {
        data[i] = (Math.random() * 2 - 1) * (1 - i / data.length) ** 3;
      }
      const source = ctx.createBufferSource();
      source.buffer = buffer;
      const filter = ctx.createBiquadFilter();
      filter.type = "bandpass";
      filter.frequency.value = freq;
      const gain = ctx.createGain();
      gain.gain.value = 0.35;
      source.connect(filter).connect(gain).connect(ctx.destination);
      source.start(ctx.currentTime + at);
    };
    click(0, 2400);
    click(0.09, 1600);
    setTimeout(() => void ctx.close(), 600);
  } catch {
    // 无法播放声音时只保留白闪
  }
}

/** 四个 L 形角标，铺在容器四角。 */
function corners(size: string, width: number) {
  const base = `position:absolute;width:${size};height:${size};border:0 solid currentColor;`;
  return [
    `top:0;left:0;border-top-width:${width}px;border-left-width:${width}px;`,
    `top:0;right:0;border-top-width:${width}px;border-right-width:${width}px;`,
    `bottom:0;left:0;border-bottom-width:${width}px;border-left-width:${width}px;`,
    `bottom:0;right:0;border-bottom-width:${width}px;border-right-width:${width}px;`,
  ]
    .map((pos) => `<span style="${base}${pos}"></span>`)
    .join("");
}

/**
 * 对焦：全屏由虚到实（带一次轻微拉风箱），中央对焦框收拢变绿，
 * 随后屏幕四角的取景框合拢表示拍下；动画结束后移除，不进截图。
 */
async function focus() {
  const layer = document.createElement("div");
  layer.style.cssText = "position:fixed;inset:0;z-index:3000;pointer-events:none;";
  const blur = document.createElement("div");
  blur.style.cssText = "position:absolute;inset:0;";
  const vignette = document.createElement("div");
  vignette.style.cssText =
    "position:absolute;inset:0;background:radial-gradient(ellipse at center,transparent 50%,rgba(0,0,0,.55) 100%);";
  const center = document.createElement("div");
  center.style.cssText =
    "position:absolute;left:50%;top:50%;width:min(30vw,300px);aspect-ratio:3/2;translate:-50% -50%;";
  center.innerHTML = corners("20px", 2);
  const viewfinder = document.createElement("div");
  viewfinder.style.cssText = "position:absolute;inset:4vmin;color:rgba(255,255,255,.92);";
  viewfinder.innerHTML = corners("9vmin", 3);
  layer.append(blur, vignette, center, viewfinder);
  document.body.appendChild(layer);

  const ease = "cubic-bezier(0.22,1,0.36,1)";
  blur.animate(
    [
      { backdropFilter: "blur(18px) brightness(.9)" },
      { backdropFilter: "blur(2px) brightness(1)", offset: 0.45 },
      { backdropFilter: "blur(7px) brightness(1)", offset: 0.6 },
      { backdropFilter: "blur(0px) brightness(1)", offset: 0.85 },
      { backdropFilter: "blur(0px) brightness(1)" },
    ],
    { duration: 800, easing: "ease-in-out", fill: "forwards" },
  );
  vignette.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 300, fill: "forwards" });
  center.animate(
    [
      { scale: 1.3, opacity: 0, color: "rgba(255,255,255,.9)" },
      { scale: 0.94, opacity: 1, color: "rgba(255,255,255,.9)", offset: 0.55 },
      { scale: 1.04, opacity: 1, color: "rgba(255,255,255,.9)", offset: 0.75 },
      { scale: 1, opacity: 1, color: "rgb(134,239,172)" },
    ],
    { duration: 750, easing: ease, fill: "forwards" },
  );
  await viewfinder.animate(
    [
      { scale: 1.08, opacity: 0 },
      { scale: 0.985, opacity: 1, offset: 0.7 },
      { scale: 1, opacity: 1 },
    ],
    { duration: 320, delay: 700, easing: ease, fill: "both" },
  ).finished;
  await new Promise((resolve) => setTimeout(resolve, 120));
  await layer.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 120, fill: "forwards" })
    .finished;
  layer.remove();
}

/** 定格现场：需要识图时先隐藏界面并对焦，再截图、按快门；返回截图路径。 */
async function capture(): Promise<string | null> {
  const enabled = await photoScreenshotEnabled().catch(() => false);
  if (!enabled) {
    await focus();
    shutter();
    return null;
  }
  store.photoCapturing = true;
  try {
    await nextTick();
    await focus();
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    await new Promise((resolve) => setTimeout(resolve, 80));
    return await gameStore.captureScreenshot();
  } finally {
    store.photoCapturing = false;
    shutter();
  }
}

async function compose() {
  const profileId = providers.active?.id;
  if (photoBlocked.value || !photoFormat.value || !profileId) return false;
  focusing.value = true;
  let screenshot: string | null;
  try {
    screenshot = await capture();
  } finally {
    focusing.value = false;
  }
  return store.composePhoto(profileId, screenshot);
}

async function shoot() {
  const profileId = providers.active?.id;
  const prompt = photoPrompt.value;
  if (profileId && prompt && !photoBlocked.value) {
    await store.shootPhoto(prompt, profileId);
  }
}

async function composeAndShoot() {
  const profileId = providers.active?.id;
  const format = photoFormat.value;
  if ((await compose()) && providers.active?.id === profileId && photoFormat.value === format) {
    await shoot();
  }
}

const folds = reactive({ subjects: false, extra: false, prompt: false });
type Fold = keyof typeof folds;
const toggle = (key: Fold) => (folds[key] = !folds[key]);
const foldHeader =
  "flex w-full items-center gap-1.5 px-2 py-1.5 text-[0.66rem] text-white/50 hover:text-white/75";
const foldIcon = (key: Fold) => ["shrink-0 transition-transform", { "rotate-90": folds[key] }];

const promptArea =
  "w-full resize-y rounded-lg border border-white/10 bg-black/25 px-2 py-1.5 text-[0.66rem] text-white/80 outline-none placeholder:text-white/25 focus:border-white/25";

const tagCount = computed(
  () =>
    [store.photoTags.scene, ...store.photoTags.characters.map((c) => c.tags)]
      .join(",")
      .split(/[,，]/)
      .map((t) => t.trim())
      .filter(Boolean).length,
);

/** 收藏时不填名称则用入镜角色名。 */
const defaultTitle = computed(() =>
  store.photoSubjects
    .filter((s) => store.photoSelected.includes(s.role_id))
    .map((s) => s.name)
    .join("、"),
);

const photo = ref<PhotographySettings>();
const codexPhoto = computed(() => providers.data?.library.photography.codex);
type ReferenceSettings = Pick<
  NovelAiSettings,
  "reference_type" | "reference_strength" | "reference_fidelity"
>;
const novelai = computed(() =>
  providers.active?.settings.provider === "novelai" ? providers.active.settings.novelai : null,
);

/** 与 NovelAI 官方 V5 分辨率预设一致：竖、横、方。 */
const SIZE_GROUPS: { key: string; sizes: [number, number][] }[] = [
  {
    key: "normal",
    sizes: [
      [832, 1216],
      [1216, 832],
      [1024, 1024],
    ],
  },
  {
    key: "large",
    sizes: [
      [1024, 1536],
      [1536, 1024],
      [1472, 1472],
    ],
  },
  {
    key: "wallpaper",
    sizes: [
      [1088, 1920],
      [1920, 1088],
    ],
  },
  {
    key: "small",
    sizes: [
      [512, 768],
      [768, 512],
      [640, 640],
    ],
  },
];

const groupOfCurrent = () =>
  SIZE_GROUPS.find((g) =>
    g.sizes.some(([w, h]) => w === photo.value?.width && h === photo.value?.height),
  )?.key ?? "normal";

const sizeGroup = ref(groupOfCurrent());
const currentGroup = computed(
  () => SIZE_GROUPS.find((g) => g.key === sizeGroup.value) ?? SIZE_GROUPS[0],
);

function pickSize([width, height]: [number, number]) {
  if (!photo.value) return;
  photo.value.width = width;
  photo.value.height = height;
  void save();
}

/** 切换分组时保持当前朝向。 */
function pickGroup(key: string) {
  sizeGroup.value = key;
  if (!photo.value) return;
  const { width, height } = photo.value;
  const orientation = width === height ? 2 : width < height ? 0 : 1;
  const sizes = currentGroup.value.sizes;
  pickSize(sizes[orientation] ?? sizes[0]);
}

async function toggleSettings() {
  showSettings.value = !showSettings.value;
  if (showSettings.value) {
    try {
      await providers.load();
      photo.value = { ...providers.data!.library.photography };
      sizeGroup.value = groupOfCurrent();
    } catch (error) {
      store.photoError = String(error);
    }
  }
}

async function save() {
  if (!photo.value) return false;
  try {
    await providers.change({ action: "photography", settings: { ...photo.value } });
    return true;
  } catch (error) {
    store.photoError = String(error);
    return false;
  }
}

async function saveCodexReferences() {
  const settings = photo.value;
  if (!settings) return;
  savingCodexSettings.value = true;
  try {
    if (!(await save())) {
      settings.use_codex_references = providers.data?.library.photography.use_codex_references ?? true;
    }
  } finally {
    savingCodexSettings.value = false;
  }
}

async function saveCodexSettings(changes: Partial<CodexPhotographySettings>) {
  const provider = providers.active;
  const settings = codexPhoto.value;
  if (!settings || provider?.settings.provider !== "codex" || photoBlocked.value) return;
  savingCodexSettings.value = true;
  try {
    await providers.change({
      action: "codex_photography",
      id: provider.id,
      settings: { ...settings, ...changes },
    });
    store.photoError = "";
  } catch (error) {
    store.photoError = String(error);
  } finally {
    savingCodexSettings.value = false;
  }
}

function saveReferences(fields: Partial<ReferenceSettings>) {
  if (providers.active && novelai.value)
    void providers
      .change({ action: "photo_references", id: providers.active.id, ...fields })
      .catch((error) => {
        store.photoError = String(error);
      });
}

onMounted(() => {
  void store.loadPhotoSubjects();
  void providers.load().catch((error) => {
    store.photoError = String(error);
  });
});
</script>

<style>
.photo-shimmer {
  animation: photo-shimmer 1.6s ease-in-out infinite;
}

@keyframes photo-shimmer {
  from {
    translate: -100% 0;
  }
  to {
    translate: 100% 0;
  }
}
</style>
