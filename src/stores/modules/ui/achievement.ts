import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getAchievementTree } from "@/api/services/achievement";

/** 后端类型；剧本成就可能是 adventure 或旧的 common/rare */
export type AchievementType = string;
export type AchievementKind = "progress" | "achievement" | "challenge";

export interface Achievement {
  id: string;
  title: string;
  description: string;
  type: AchievementType;
  requirement?: string;
  icon?: string;
  pos?: [number, number];
  parents?: string[];
  rewards?: string[];
  imgUrl?: string;
  audioUrl?: string;
  duration?: number;
  unlocked?: boolean;
  unlocked_at?: string;
  current_progress?: number;
  target_progress?: number;
  hidden?: boolean;
}

export interface AchievementPage {
  id: string;
  name: string;
  icon?: string;
  achievements: Achievement[];
}

export interface AchievementCategory {
  id: string;
  name: string;
  icon?: string;
  pages: AchievementPage[];
}

/** 统一为三种展示类型 */
export function achievementKind(type?: string): AchievementKind {
  if (type === "progress" || type === "challenge") return type;
  if (type === "rare") return "challenge";
  return "achievement";
}

interface AchievementState {
  queue: Achievement[];
  current: Achievement | null;
  isVisible: boolean;
  tree: AchievementCategory[];
  treeRequest: number;
}

const DEFAULT_DURATION = 3500;

export const useAchievementStore = defineStore("achievement", {
  state: (): AchievementState => ({
    queue: [],
    current: null,
    isVisible: false,
    tree: [],
    treeRequest: 0,
  }),

  getters: {
    collectionProgress(state) {
      const items = state.tree.flatMap((category) =>
        category.pages.flatMap((page) => page.achievements),
      );
      return { unlocked: items.filter((item) => item.unlocked).length, total: items.length };
    },
    findAchievement: (state) => (id: string) => {
      for (const category of state.tree) {
        for (const page of category.pages) {
          const found = page.achievements.find((a) => a.id === id);
          if (found) return found;
        }
      }
      return undefined;
    },
  },

  actions: {
    addAchievement(achievement: Omit<Achievement, "id">) {
      const id = Date.now().toString() + Math.random().toString(36).substring(2);
      this.queue.push({
        id,
        duration: DEFAULT_DURATION,
        ...achievement,
      } as Achievement);
      this.processQueue();
    },

    processQueue() {
      if (this.isVisible || this.queue.length === 0) return;

      const next = this.queue.shift();
      if (next) {
        this.current = next;

        this.current.duration = this.current.duration || DEFAULT_DURATION;
        this.current.audioUrl =
          this.current.audioUrl ||
          (achievementKind(this.current.type) === "challenge"
            ? "/audio_effects/achievement_rare.wav"
            : "/audio_effects/achievement_common.wav");
        this.isVisible = true;

        setTimeout(() => {
          this.hideAchievement();
        }, this.current.duration);
      }
    },

    hideAchievement() {
      this.isVisible = false;

      setTimeout(() => {
        this.current = null;
        this.processQueue();
      }, 500);
    },

    /**
     * 通知后端请求解锁成就
     */
    notifyBackendUnlock(achievementData: Omit<Achievement, "id"> & { id?: string }) {
      if (achievementData.id) {
        invoke("unlock_achievement", { achievementId: achievementData.id });
      }
    },

    /** 获取成就分类树 */
    async fetchAchievements() {
      const request = ++this.treeRequest;
      try {
        const tree = await getAchievementTree();
        if (request === this.treeRequest) this.tree = tree;
      } catch (error) {
        console.error("获取成就列表失败:", error);
      }
    },

    /**
     * 监听后端推送的成就解锁消息（Tauri 事件）
     */
    listenForUnlocks() {
      listen<Achievement>("achievement:unlocked", (event) => {
        const data = event.payload;
        if (!data) return;

        const { id, title, description, type, imgUrl, audioUrl, duration } = data;

        // 更新分类树中的状态；隐藏成就解锁时同步真实文案
        const node = id ? this.findAchievement(id) : undefined;
        if (node) {
          node.unlocked = true;
          node.unlocked_at = data.unlocked_at ?? new Date().toISOString();
          node.current_progress = node.target_progress;
          if (title) node.title = title;
          if (description) node.description = description;
          if (data.requirement) node.requirement = data.requirement;
        }

        this.queue.push({
          id,
          title,
          description,
          type,
          imgUrl,
          audioUrl,
          duration: duration || DEFAULT_DURATION,
        });
        this.processQueue();
      });
    },
  },
});
