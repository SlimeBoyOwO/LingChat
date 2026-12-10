import { invoke } from "@tauri-apps/api/core";
import type { AchievementCategory } from "@/stores/modules/ui/achievement";

export const getAchievementTree = async (): Promise<AchievementCategory[]> => {
  return invoke("get_achievement_tree");
};

export const unlockAchievement = async (achievementId: string): Promise<void> => {
  await invoke("unlock_achievement", { achievementId });
};

/** 计数型成就增加进度，到达目标时后端自动解锁并弹窗 */
export const incrementAchievementProgress = async (
  achievementId: string,
  amount = 1,
): Promise<void> => {
  await invoke("increment_achievement_progress", { achievementId, amount });
};

export const resetAchievements = async (ids: string[]): Promise<void> => {
  await invoke("reset_achievements", { ids });
};
