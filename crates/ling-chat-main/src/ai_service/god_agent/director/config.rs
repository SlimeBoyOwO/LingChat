//! 导演 Agent 配置：单轮对话的工具调用轮次上限。

use tauri::AppHandle;

use crate::config::keys;
use crate::utils::settings;

/// 导演工具调用轮次上限的默认值与范围。
pub const DEFAULT_DIRECTOR_TOOL_ROUNDS: u32 = 12;
pub const MIN_DIRECTOR_TOOL_ROUNDS: u32 = 1;
pub const MAX_DIRECTOR_TOOL_ROUNDS: u32 = 64;

/// 导演运行参数。
#[derive(Debug, Clone, Copy)]
pub struct DirectorConfig {
    /// 单轮对话可连续调用工具的最大轮数。
    pub tool_rounds: u32,
}

impl Default for DirectorConfig {
    fn default() -> Self {
        Self {
            tool_rounds: DEFAULT_DIRECTOR_TOOL_ROUNDS,
        }
    }
}

impl DirectorConfig {
    /// 从 Tauri store 加载配置。每轮对话开始时现读，保存设置后下一轮即生效。
    pub fn load(app: &AppHandle) -> Self {
        let min = MIN_DIRECTOR_TOOL_ROUNDS as usize;
        let max = MAX_DIRECTOR_TOOL_ROUNDS as usize;
        let tool_rounds = settings::read_usize(app, keys::GOD_AGENT_DIRECTOR_TOOL_ROUNDS)
            .map(|value| value.clamp(min, max) as u32)
            .unwrap_or(DEFAULT_DIRECTOR_TOOL_ROUNDS);
        Self { tool_rounds }
    }
}
