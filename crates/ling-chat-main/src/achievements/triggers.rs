use chrono::Timelike;

use crate::achievements::manager::AchievementManager;
use crate::achievements::types::Achievement;

/// 成就触发器：根据用户消息判断是否触发成就进度。
pub struct AchievementTriggerHandler;

impl AchievementTriggerHandler {
    pub fn handle_user_message(
        message: &str,
        manager: &mut AchievementManager,
    ) -> Vec<Achievement> {
        let mut unlocked = Vec::new();
        if message.is_empty() {
            return unlocked;
        }

        // 系统/番茄钟消息以 '{' 开头，不计入聊天次数
        if message.trim().starts_with('{') {
            return unlocked;
        }

        unlocked.extend(Self::update_chat_progress(manager));
        if let Some(a) = Self::check_night_owl(manager) {
            unlocked.push(a);
        }
        if message.contains("我喜欢你")
            && let Some(a) = manager.unlock("love_confession")
        {
            unlocked.push(a);
        }

        unlocked
    }

    /// 新对话的第一句玩家台词
    pub fn handle_first_user_line(
        message: &str,
        manager: &mut AchievementManager,
    ) -> Option<Achievement> {
        if is_galgame_confession(message) {
            return manager.unlock("galgame_confession");
        }
        None
    }

    /// 一轮完整的 AI 回复
    pub fn handle_ai_reply(reply: &str, manager: &mut AchievementManager) -> Vec<Achievement> {
        let checks = [
            (contains_swear(reply), "ai_swear"),
            (contains_naughty(reply), "ai_naughty"),
        ];
        checks
            .into_iter()
            .filter(|(hit, _)| *hit)
            .filter_map(|(_, id)| manager.unlock(id))
            .collect()
    }

    fn update_chat_progress(manager: &mut AchievementManager) -> Vec<Achievement> {
        let mut unlocked = Vec::new();
        if let Some(a) = manager.increment_progress("first_chat", 1) {
            unlocked.push(a);
        }
        for id in ["chat_familiar", "old_couple"] {
            if let Some(a) = manager.increment_progress(id, 1) {
                unlocked.push(a);
            }
        }
        unlocked
    }

    fn check_night_owl(manager: &mut AchievementManager) -> Option<Achievement> {
        let now = chrono::Local::now();
        let hour = now.hour();
        if !(4..23).contains(&hour) {
            return manager.increment_progress("night_owl", 1);
        }
        None
    }
}

/// 去掉空白与标点后比较，容忍「我喜欢你,做我的对象吧！」这类写法
fn is_galgame_confession(message: &str) -> bool {
    let normalized: String = message
        .chars()
        .filter(|c| {
            !c.is_whitespace() && !c.is_ascii_punctuation() && !"，。！？、～…".contains(*c)
        })
        .collect();
    normalized == "我喜欢你做我的对象吧"
}

fn contains_swear(reply: &str) -> bool {
    reply.contains("你妈")
}

fn contains_naughty(reply: &str) -> bool {
    const PHRASES: [&str; 4] = ["那里不可以", "要高潮了", "不要那里", "轻、轻一点"];
    PHRASES.iter().any(|phrase| reply.contains(phrase))
}
