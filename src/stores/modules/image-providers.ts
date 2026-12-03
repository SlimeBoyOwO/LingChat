import { computed, onScopeDispose, shallowRef } from "vue";
import { defineStore } from "pinia";
import { listen } from "@tauri-apps/api/event";
import {
  getImageProviderSettings,
  updateImageProviderSettings,
  type ImageProviderSettings,
  type ImageProfileChange,
} from "@/api/services/image-generation";

export const useImageProvidersStore = defineStore("image-providers", () => {
  const data = shallowRef<ImageProviderSettings | null>(null);
  const active = computed(() =>
    data.value?.library.profiles.find((p) => p.id === data.value?.library.active_id),
  );
  let pending: Promise<void> = Promise.resolve();
  function enqueue(operation: () => Promise<void>) {
    const result = pending.then(operation);
    pending = result.catch(() => {});
    return result;
  }
  function load() {
    return enqueue(async () => {
      data.value = await getImageProviderSettings();
    });
  }
  function change(change: ImageProfileChange) {
    return enqueue(async () => {
      const library = await updateImageProviderSettings(change);
      data.value = data.value ? { ...data.value, library } : await getImageProviderSettings();
    });
  }

  const subscription = listen("image-generation:settings-changed", () => {
    void load().catch((error) => console.warn("[ImageGeneration] 刷新供应商失败", error));
  }).catch((error) => console.warn("[ImageGeneration] 监听供应商变化失败", error));
  onScopeDispose(() => {
    void subscription.then((stop) => stop?.());
  });
  return { data, active, load, change };
});
