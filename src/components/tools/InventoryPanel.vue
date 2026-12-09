<template>
  <div class="flex flex-col gap-3">
    <Button
      type="nav"
      class="flex items-center gap-2 px-4 py-2 text-white transition-colors"
      :active="open"
      v-show="!uiStore.showSettings"
      @click="toggle"
    >
      <Backpack :size="18" class="shrink-0" />
      <h3 class="m-0 hidden text-lg font-bold xl:block">{{ $t("ui.inventory.title") }}</h3>
      <span
        v-if="store.total > 0"
        class="rounded-full bg-white/15 px-1.5 text-xs leading-5 tabular-nums"
      >
        {{ store.total }}
      </span>
    </Button>

    <GlassStage :open="open" :label="$t('ui.inventory.title')" @close="open = false">
      <GlassSplit pane="main" class="max-w-[560px]" :title="$t('ui.inventory.title')">
        <template #lead>
          <Backpack :size="22" :stroke-width="1.7" class="shrink-0 text-(--stage-accent)" />
        </template>
        <template #actions>
          <span class="shrink-0 text-xs text-(--muted) tabular-nums">
            {{ $t("ui.inventory.count", { count: store.total }) }}
          </span>
        </template>

        <p
          v-if="store.items.length === 0"
          class="rounded-xl border border-dashed border-(--rule) px-4 py-8 text-center text-sm text-(--muted)"
        >
          {{ $t("ui.inventory.empty") }}
        </p>
        <ul v-else class="stage-list overflow-hidden">
          <li
            v-for="item in store.items"
            :key="item.name"
            class="flex items-center gap-3 px-4 py-3"
          >
            <div class="min-w-0 flex-1">
              <p class="truncate text-sm font-medium text-(--ink)">
                {{ item.name }}
                <span class="ms-1 text-xs font-normal text-(--muted) tabular-nums">
                  ×{{ item.count }}
                </span>
              </p>
              <p v-if="item.description" class="mt-0.5 text-xs leading-relaxed text-(--muted)">
                {{ item.description }}
              </p>
            </div>
            <button
              type="button"
              class="stage-btn-primary shrink-0"
              :disabled="store.using !== ''"
              @click="use(item.name)"
            >
              {{ store.using === item.name ? $t("ui.inventory.using") : $t("ui.inventory.use") }}
            </button>
          </li>
        </ul>
        <p class="mt-4 px-1 text-xs leading-relaxed text-(--muted)">
          {{ $t("ui.inventory.hint") }}
        </p>
      </GlassSplit>
    </GlassStage>
  </div>
</template>

<script setup lang="ts">
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Backpack } from "@lucide/vue";
import Button from "@/components/base/widget/Button.vue";
import GlassSplit from "@/components/ui/GlassSplit.vue";
import GlassStage from "@/components/ui/GlassStage.vue";
import { useInventoryStore } from "@/stores/modules/inventory";
import { useUIStore } from "@/stores/modules/ui/ui";

const { t } = useI18n();
const store = useInventoryStore();
const uiStore = useUIStore();

const open = ref(false);

function toggle() {
  open.value = !open.value;
  if (open.value) void store.refresh();
}

async function use(name: string) {
  try {
    await store.use(name);
  } catch (error) {
    uiStore.showNotification({
      type: "error",
      title: t("ui.inventory.useFailed"),
      message: String(error),
      skipTipsCheck: true,
    });
  }
}

watch(
  () => uiStore.showSettings,
  (show) => {
    if (show) open.value = false;
  },
);
</script>
