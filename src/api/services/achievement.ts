import { invoke } from "@tauri-apps/api/core";
import type { AchievementCategory } from "@/stores/modules/ui/achievement";

export const getAchievementTree = async (): Promise<AchievementCategory[]> => {
  return invoke("get_achievement_tree");
};

export const unlockAchievement = async (achievementId: string): Promise<void> => {
  await invoke("unlock_achievement", { achievementId });
};

export const resetAchievements = async (ids: string[]): Promise<void> => {
  await invoke("reset_achievements", { ids });
};
