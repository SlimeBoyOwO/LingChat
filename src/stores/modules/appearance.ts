import { computed, onScopeDispose, shallowRef } from "vue";
import { defineStore } from "pinia";

export const affectionThemes = ["journal", "radar"] as const;
export const affectionColorModes = ["pet", "light", "dark"] as const;

function storedChoice<T extends string>(key: string, choices: readonly T[]) {
  function read() {
    const saved = localStorage.getItem(key);
    return choices.find((choice) => choice === saved) ?? choices[0];
  }
  const current = shallowRef<T>(read());
  function sync(event: StorageEvent) {
    if (event.storageArea === localStorage && (event.key === key || event.key === null)) {
      current.value = read();
    }
  }
  window.addEventListener("storage", sync);
  onScopeDispose(() => window.removeEventListener("storage", sync));
  return computed({
    get: () => current.value,
    set: (value: T) => {
      localStorage.setItem(key, value);
      current.value = value;
    },
  });
}

export const useAppearanceStore = defineStore("appearance", () => {
  const petPreference = storedChoice("lingchat-dark-mode", ["false", "true"] as const);
  const petDarkMode = computed(() => petPreference.value === "true");
  function togglePetTheme() {
    petPreference.value = petDarkMode.value ? "false" : "true";
  }

  const affectionTheme = storedChoice("lingchat-affection-theme", affectionThemes);
  const affectionColorMode = storedChoice("lingchat-affection-color-mode", affectionColorModes);
  const affectionDarkMode = computed(() =>
    affectionColorMode.value === "pet" ? petDarkMode.value : affectionColorMode.value === "dark",
  );
  return { petDarkMode, togglePetTheme, affectionTheme, affectionColorMode, affectionDarkMode };
});
