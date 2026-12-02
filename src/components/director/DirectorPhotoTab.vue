<template>
  <div class="flex h-full min-h-0 flex-col">
    <div class="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 pt-1 pb-3 text-[0.72rem]">
      <section>
        <div class="mb-1.5 flex items-center text-[0.66rem] text-white/40">
          <span>{{ $t("game.director.photo.subjects") }}</span>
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
      </section>

      <section>
        <p class="mb-1.5 text-[0.66rem] text-white/40">{{ $t("game.director.photo.extra") }}</p>
        <textarea
          v-model="store.photoExtra"
          rows="2"
          class="w-full resize-none rounded-lg border border-white/10 bg-black/25 px-2 py-1.5 text-white/85 outline-none placeholder:text-white/25 focus:border-white/25"
          :placeholder="$t('game.director.photo.extraPlaceholder')"
        ></textarea>
        <button
          class="mt-1.5 inline-flex w-full items-center justify-center gap-1.5 rounded-lg border border-white/12 py-1.5 text-white/75 transition-colors hover:bg-white/8 disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="!!store.photoBusy || !store.available"
          @click="store.composePhoto()"
        >
          <Sparkles :size="12" :class="{ 'animate-pulse': store.photoBusy === 'compose' }" />
          {{
            store.photoBusy === "compose"
              ? $t("game.director.photo.composing")
              : $t("game.director.photo.compose")
          }}
        </button>
      </section>

      <section>
        <p class="mb-1.5 text-[0.66rem] text-white/40">{{ $t("game.director.photo.tags") }}</p>
        <textarea
          v-model="store.photoTags"
          rows="5"
          spellcheck="false"
          class="w-full resize-y rounded-lg border border-white/10 bg-black/25 px-2 py-1.5 font-mono text-[0.66rem] text-white/80 outline-none placeholder:text-white/25 focus:border-white/25"
          :placeholder="$t('game.director.photo.tagsPlaceholder')"
        ></textarea>
        <button
          class="bg-brand/80 hover:bg-brand mt-1.5 inline-flex w-full items-center justify-center gap-1.5 rounded-lg py-1.5 text-white transition-colors disabled:cursor-not-allowed disabled:opacity-40"
          :disabled="!!store.photoBusy"
          @click="store.shootPhoto()"
        >
          <Camera :size="12" :class="{ 'animate-pulse': store.photoBusy === 'shoot' }" />
          {{
            store.photoBusy === "shoot"
              ? $t("game.director.photo.shooting")
              : $t("game.director.photo.shoot")
          }}
        </button>
      </section>

      <p v-if="store.photoError" class="text-[0.68rem] break-all text-red-300/90">
        {{ store.photoError }}
      </p>

      <section v-if="store.photoPreview">
        <img
          :src="store.photoPreview"
          class="w-full rounded-lg border border-white/10"
          :alt="$t('game.director.photo.preview')"
        />
        <div class="mt-1.5 flex gap-2">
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
          <label class="block">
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
          <div>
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
          <label class="flex items-center gap-2 text-white/70">
            <input v-model="photo.use_references" type="checkbox" @change="save" />
            {{ $t("game.director.photo.useReferences") }}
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
          <p class="text-[0.62rem] leading-relaxed text-white/30">
            {{ $t("game.director.photo.settingsHint") }}
          </p>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Camera, ChevronDown, Heart, RefreshCw, Settings2, Sparkles, Trash2 } from "@lucide/vue";
import { useDirectorStore } from "@/stores/modules/director";
import { useImageProvidersStore } from "@/stores/modules/image-providers";
import type { PhotographySettings, NovelAiSettings } from "@/api/services/image-generation";

const store = useDirectorStore();
const providers = useImageProvidersStore();
const showSettings = ref(false);

const photo = ref<PhotographySettings>();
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
  save();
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

function save() {
  if (photo.value)
    void providers
      .change({ action: "photography", settings: { ...photo.value } })
      .catch((error) => {
        store.photoError = String(error);
      });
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
});
</script>
