//! 导演状态与调度：小剧本草案的状态机、周期判定与令牌。
//!
//! 状态流转：空闲 → 生成中 → 待确认 → 投放中 → 空闲；任一环节出错进失败。
//! 令牌防迟到结果覆盖新状态；间隔基线只在全部投放成功后推进。

use serde::Serialize;
use serde_json::Value;

use crate::ai_service::types::ToolCall;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftState {
    Idle,
    Generating,
    Pending,
    Applying,
    Failed,
}

impl DraftState {
    pub fn as_str(self) -> &'static str {
        match self {
            DraftState::Idle => "idle",
            DraftState::Generating => "generating",
            DraftState::Pending => "pending",
            DraftState::Applying => "applying",
            DraftState::Failed => "failed",
        }
    }

    pub fn can_move_to(self, next: DraftState) -> bool {
        matches!(
            (self, next),
            (DraftState::Idle, DraftState::Generating)
                | (DraftState::Generating, DraftState::Pending)
                | (DraftState::Generating, DraftState::Failed)
                | (DraftState::Generating, DraftState::Idle)
                | (DraftState::Pending, DraftState::Applying)
                | (DraftState::Pending, DraftState::Idle)
                | (DraftState::Applying, DraftState::Idle)
                | (DraftState::Applying, DraftState::Failed)
                | (DraftState::Failed, DraftState::Idle)
                | (DraftState::Failed, DraftState::Generating)
        )
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftEvent {
    pub event_type: String,
    pub arguments: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftScript {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub events: Vec<DraftEvent>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSnapshot {
    pub state: String,
    pub draft: Option<DraftScript>,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct DraftSlot {
    pub state: Option<DraftState>,
    pub draft: Option<DraftScript>,
    pub error: Option<String>,
    /// 每次生成领一个递增令牌，回来时校验，防迟到覆盖。
    pub token: u64,
    pub baseline: usize,
    pub enabled: bool,
    pub interval: usize,
    /// 已投放过的剧本标题，避免重复安排同一个转折。
    pub played: Vec<String>,
}

impl Default for DraftSlot {
    fn default() -> Self {
        Self {
            state: None,
            draft: None,
            error: None,
            token: 0,
            baseline: 0,
            enabled: false,
            // 这里必须是默认间隔，不能是 0：0 会让新档每一轮都触发生成
            interval: Self::DEFAULT_INTERVAL,
            played: Vec::new(),
        }
    }
}

impl DraftSlot {
    pub const DEFAULT_INTERVAL: usize = 5;
    pub const MIN_INTERVAL: usize = 1;
    pub const MAX_INTERVAL: usize = 20;

    pub fn state(&self) -> DraftState {
        self.state.unwrap_or(DraftState::Idle)
    }

    /// 迁移校验：不合法就返回原因，状态不变。
    pub fn transition(&mut self, next: DraftState) -> Result<(), String> {
        let current = self.state();
        if !current.can_move_to(next) {
            return Err(format!(
                "草案状态不能从 {} 变到 {}",
                current.as_str(),
                next.as_str()
            ));
        }
        self.state = Some(next);
        if next == DraftState::Failed {
            // 失败保留原因，等丢弃或重来时清
        } else {
            self.error = None;
        }
        Ok(())
    }

    pub fn next_token(&mut self) -> u64 {
        self.token += 1;
        self.token
    }

    pub fn token_is_current(&self, token: u64) -> bool {
        self.token == token
    }

    pub fn snapshot(&self) -> DraftSnapshot {
        DraftSnapshot {
            state: self.state().as_str().to_string(),
            draft: self.draft.clone(),
            error: self.error.clone(),
        }
    }

    pub fn should_generate(&self, free_dialogue: bool, player_turns: usize) -> bool {
        if !free_dialogue || !self.enabled || self.state() != DraftState::Idle {
            return false;
        }
        player_turns >= self.baseline + self.interval.max(Self::MIN_INTERVAL)
    }

    /// 投放成功后推进基线：失败的那段没演成，不该占用本轮额度。
    pub fn advance_baseline(&mut self, player_turns: usize, title: Option<String>) {
        self.baseline = player_turns;
        if let Some(title) = title.filter(|t| !t.trim().is_empty()) {
            self.played.push(title);
            let keep = self.played.len().saturating_sub(8);
            self.played.drain(..keep);
        }
    }
}

/// 把模型给出的草案解析成事件列表；格式不对时返回可读原因，模型能照着改。
pub fn parse_draft(payload: &Value) -> Result<(String, String, Vec<DraftEvent>), String> {
    let title = payload
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("小剧本")
        .trim()
        .to_string();
    let summary = payload
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let events = payload
        .get("events")
        .and_then(Value::as_array)
        .ok_or_else(|| "草案缺少 events 数组".to_string())?;
    let mut out = Vec::with_capacity(events.len());
    for event in events {
        let event_type = event
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| "草案里有一条事件缺少 type".to_string())?
            .to_string();
        let arguments = event.get("arguments").cloned().unwrap_or(Value::Null);
        out.push(DraftEvent { event_type, arguments, problem: None });
    }
    Ok((title, summary, out))
}

pub fn to_calls(draft: &DraftScript) -> Vec<ToolCall> {
    draft
        .events
        .iter()
        .enumerate()
        .map(|(index, event)| ToolCall {
            id: format!("{}-{index}", draft.id),
            type_: "function".to_string(),
            function: crate::ai_service::types::FunctionCall {
                name: format!("director_{}", event.event_type),
                arguments: event.arguments.to_string(),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 非法状态迁移被拒绝() {
        let mut slot = DraftSlot::default();
        assert!(slot.transition(DraftState::Applying).is_err());
        assert_eq!(slot.state(), DraftState::Idle);
        assert!(slot.transition(DraftState::Generating).is_ok());
        assert!(slot.transition(DraftState::Applying).is_err());
        assert!(slot.transition(DraftState::Pending).is_ok());
    }

    #[test]
    fn 间隔基线只在成功投放后推进() {
        let mut slot = DraftSlot { enabled: true, interval: 3, ..Default::default() };
        assert!(!slot.should_generate(true, 2));
        assert!(slot.should_generate(true, 3));
        // 失败不推进基线：第 4 轮仍然该生成
        slot.advance_baseline(0, None);
        assert!(slot.should_generate(true, 3));
        slot.advance_baseline(3, Some("雨夜".to_string()));
        assert!(!slot.should_generate(true, 4));
        assert!(slot.should_generate(true, 6));
    }

    #[test]
    fn 固定剧本期间不触发() {
        let slot = DraftSlot { enabled: true, interval: 1, ..Default::default() };
        assert!(!slot.should_generate(false, 99));
    }

    #[test]
    fn 迟到令牌不会覆盖状态() {
        let mut slot = DraftSlot::default();
        let old = slot.next_token();
        let new = slot.next_token();
        assert!(!slot.token_is_current(old));
        assert!(slot.token_is_current(new));
    }
}
