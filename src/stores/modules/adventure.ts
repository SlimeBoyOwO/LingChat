import { defineStore } from "pinia";
import {
  getCharacterAdventures,
  getAllAdventures,
  startAdventure,
  checkUnlocks,
  resetAdventure,
  type AdventureInfo,
  type UnlockedAdventure,
} from "@/api/services/adventure";

export interface AdventureState {
  currentCharacterAdventures: AdventureInfo[];
  allAdventures: AdventureInfo[];
  unlockNotifications: UnlockedAdventure[];
  loading: boolean;
  characterRequest: number;
  loadedCharacterFolder: string | null;
}

export const useAdventureStore = defineStore("adventure", {
  state: (): AdventureState => ({
    currentCharacterAdventures: [],
    allAdventures: [],
    unlockNotifications: [],
    loading: false,
    characterRequest: 0,
    loadedCharacterFolder: null,
  }),

  getters: {
    unlockedCount: (state) => {
      return state.currentCharacterAdventures.filter((adv) => adv.status !== "locked").length;
    },

    completedCount: (state) => {
      return state.currentCharacterAdventures.filter((adv) => adv.status === "completed").length;
    },

    inProgressAdventures: (state) => {
      return state.currentCharacterAdventures.filter((adv) => adv.status === "in_progress");
    },

    sortedAdventures: (state) => {
      return [...state.currentCharacterAdventures].sort((a, b) => a.order - b.order);
    },
  },

  actions: {
    async fetchCharacterAdventures(characterFolder: string) {
      const request = ++this.characterRequest;
      this.loading = true;
      try {
        const adventures = await getCharacterAdventures(characterFolder);
        if (request === this.characterRequest) {
          this.currentCharacterAdventures = adventures;
          this.loadedCharacterFolder = characterFolder;
        }
      } catch (error) {
        if (request === this.characterRequest) {
          this.currentCharacterAdventures = [];
          this.loadedCharacterFolder = null;
        }
        console.error("[AdventureStore] Failed to fetch adventures:", error);
        throw error;
      } finally {
        if (request === this.characterRequest) this.loading = false;
      }
    },

    async fetchAllAdventures() {
      this.loading = true;
      try {
        this.allAdventures = await getAllAdventures();
      } catch (error) {
        console.error("获取所有冒险列表失败:", error);
        throw error;
      } finally {
        this.loading = false;
      }
    },

    async startAdventure(adventureFolder: string) {
      try {
        await startAdventure(adventureFolder);
        const adventure = this.currentCharacterAdventures.find(
          (adv) => adv.adventure_folder === adventureFolder,
        );
        if (adventure) {
          adventure.status = "in_progress";
        }
      } catch (error) {
        console.error("启动冒险失败:", error);
        throw error;
      }
    },

    async checkUnlocks() {
      try {
        const newlyUnlocked = await checkUnlocks();
        if (newlyUnlocked.length > 0) {
          this.unlockNotifications.push(...newlyUnlocked);
        }
        return newlyUnlocked;
      } catch (error) {
        console.error("检测冒险解锁失败:", error);
        throw error;
      }
    },

    async resetAdventure(adventureFolder: string) {
      try {
        await resetAdventure(adventureFolder);
        const adventure = this.currentCharacterAdventures.find(
          (adv) => adv.adventure_folder === adventureFolder,
        );
        if (adventure) {
          adventure.status = "unlocked";
          adventure.completed_at = undefined;
        }
      } catch (error) {
        console.error("重置冒险失败:", error);
        throw error;
      }
    },

    popUnlockNotification(): UnlockedAdventure | undefined {
      return this.unlockNotifications.shift();
    },

    clearUnlockNotifications() {
      this.unlockNotifications = [];
    },

    markAdventureCompleted(adventureFolder: string) {
      const adventure = this.currentCharacterAdventures.find(
        (adv) => adv.adventure_folder === adventureFolder,
      );
      if (adventure) {
        adventure.status = "completed";
        adventure.completed_at = new Date().toISOString();
      }
    },

    /**
     * 后端解锁某条羁绊后同步本地列表状态。
     * 不写这一步的话，面板要等到下次重新拉取才会脱离「锁定」外观，
     * 玩家会觉得解锁通知弹了但剧本还是点不开。
     */
    markAdventureUnlocked(adventureFolder: string) {
      const adventure = this.currentCharacterAdventures.find(
        (adv) => adv.adventure_folder === adventureFolder,
      );
      if (adventure && adventure.status === "locked") {
        adventure.status = "unlocked";
        adventure.unlocked_at = new Date().toISOString();
      }
    },
  },
});
