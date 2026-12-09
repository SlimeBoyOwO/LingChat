<template>
  <div class="space-y-7">
    <GlassSection :title="$t('settings.stats.title')" :desc="$t('settings.stats.desc')">
      <template #actions>
        <button type="button" class="stage-btn" :disabled="saving" @click="add">
          {{ $t("settings.stats.add") }}
        </button>
      </template>

      <p
        v-if="definitions.length === 0"
        class="px-4 py-8 text-center text-sm text-(--muted) md:px-5"
      >
        {{ $t("settings.stats.empty") }}
      </p>

      <div
        v-for="(definition, index) in definitions"
        :key="index"
        class="space-y-3 px-4 py-4 md:px-5"
      >
        <div class="flex flex-wrap items-center gap-3">
          <input
            v-model="definition.key"
            class="stage-field min-w-0 flex-1 basis-40 py-2"
            :placeholder="$t('settings.stats.keyPlaceholder')"
          />
          <input
            v-model="definition.name"
            class="stage-field min-w-0 flex-1 basis-40 py-2"
            :placeholder="$t('settings.stats.namePlaceholder')"
          />
          <button type="button" class="stage-btn shrink-0" @click="remove(index)">
            {{ $t("settings.stats.remove") }}
          </button>
        </div>
        <input
          v-model="definition.description"
          class="stage-field w-full py-2"
          :placeholder="$t('settings.stats.descriptionPlaceholder')"
        />
        <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <label class="space-y-1">
            <span class="text-xs text-(--muted)">{{ $t("settings.stats.default") }}</span>
            <input
              v-model.number="definition.default"
              type="number"
              class="stage-field w-full py-2 font-mono tabular-nums"
            />
          </label>
          <label class="space-y-1">
            <span class="text-xs text-(--muted)">{{ $t("settings.stats.min") }}</span>
            <input
              v-model.number="definition.min"
              type="number"
              class="stage-field w-full py-2 font-mono tabular-nums"
              :placeholder="$t('settings.stats.unlimited')"
            />
          </label>
          <label class="space-y-1">
            <span class="text-xs text-(--muted)">{{ $t("settings.stats.max") }}</span>
            <input
              v-model.number="definition.max"
              type="number"
              class="stage-field w-full py-2 font-mono tabular-nums"
              :placeholder="$t('settings.stats.unlimited')"
            />
          </label>
          <label class="space-y-1">
            <span class="text-xs text-(--muted)">{{ $t("settings.stats.unit") }}</span>
            <input v-model="definition.unit" class="stage-field w-full py-2" />
          </label>
        </div>
      </div>

      <div class="space-y-2 px-4 py-3.5 md:px-5">
        <button type="button" class="stage-btn-primary" :disabled="saving" @click="save">
          {{ saving ? $t("settings.stats.saving") : $t("settings.stats.save") }}
        </button>
        <p v-if="message" class="text-sm" :class="messageOk ? 'text-(--improved)' : 'text-red-300'">
          {{ message }}
        </p>
      </div>
    </GlassSection>
  </div>
</template>

<script setup lang="ts">
import { onActivated, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { getStatDefinitions, saveStatDefinitions, type StatDefinition } from "@/api/services/stats";
import GlassSection from "@/components/ui/GlassSection.vue";

const { t } = useI18n();

/** 编辑中的定义；下限 / 上限留空时是空字符串，保存前再转成 null。 */
interface EditableDefinition {
  key: string;
  name: string;
  description: string;
  unit: string;
  min: number | string | null;
  max: number | string | null;
  default: number | string;
}

const definitions = ref<EditableDefinition[]>([]);
const saving = ref(false);
const message = ref("");
const messageOk = ref(false);

function toEditable(definition: StatDefinition): EditableDefinition {
  return { ...definition, min: definition.min ?? "", max: definition.max ?? "" };
}

function toOptionalNumber(value: number | string | null): number | null {
  if (value === null || value === "") return null;
  const number = Number(value);
  return Number.isFinite(number) ? number : null;
}

async function load() {
  try {
    definitions.value = (await getStatDefinitions()).map(toEditable);
  } catch (e) {
    message.value = t("settings.stats.loadFailed", { error: String(e) });
    messageOk.value = false;
  }
}

function add() {
  definitions.value.push({
    key: "",
    name: "",
    description: "",
    unit: "",
    min: "",
    max: "",
    default: 0,
  });
}

function remove(index: number) {
  definitions.value.splice(index, 1);
}

async function save() {
  const payload: StatDefinition[] = [];
  for (const definition of definitions.value) {
    const value = Number(definition.default);
    if (definition.default === "" || !Number.isFinite(value)) {
      message.value = t("settings.stats.invalidDefault");
      messageOk.value = false;
      return;
    }
    payload.push({
      key: definition.key,
      name: definition.name,
      description: definition.description,
      unit: definition.unit,
      min: toOptionalNumber(definition.min),
      max: toOptionalNumber(definition.max),
      default: value,
    });
  }
  saving.value = true;
  try {
    await saveStatDefinitions(payload);
    definitions.value = (await getStatDefinitions()).map(toEditable);
    message.value = t("settings.stats.saved");
    messageOk.value = true;
  } catch (e) {
    message.value = t("settings.stats.saveFailed", { error: String(e) });
    messageOk.value = false;
  } finally {
    saving.value = false;
  }
}

onMounted(load);
onActivated(load);
</script>
