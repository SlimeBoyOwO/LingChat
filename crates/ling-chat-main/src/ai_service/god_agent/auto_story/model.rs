use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoryPhase {
    #[default]
    Idle,
    Generating,
    Ready,
    Transition,
    Entering,
    Playing,
    Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryPlan {
    pub title: String,
    pub opening: String,
    pub events: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryCandidate {
    pub id: String,
    pub plan: StoryPlan,
    pub transition_turns: u32,
    pub narrations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoStoryState {
    pub enabled: bool,
    pub interval: u32,
    pub completed_rounds: u32,
    pub phase: StoryPhase,
    pub request_id: Option<String>,
    pub candidate: Option<StoryCandidate>,
    pub last_error: Option<String>,
    pub previous_role_id: Option<i32>,
}

impl Default for AutoStoryState {
    fn default() -> Self {
        Self {
            enabled: false,
            interval: 8,
            completed_rounds: 0,
            phase: StoryPhase::Idle,
            request_id: None,
            candidate: None,
            last_error: None,
            previous_role_id: None,
        }
    }
}

impl AutoStoryState {
    pub fn recover(&mut self) {
        self.interval = self.interval.clamp(1, 100);
        self.request_id = None;
        match self.phase {
            StoryPhase::Generating => {
                self.phase = StoryPhase::Idle;
                self.completed_rounds = 0;
                self.last_error = Some("上次剧本生成已中断，将在后续聊天中重新准备".into());
            },
            StoryPhase::Entering | StoryPhase::Playing => {
                self.phase = StoryPhase::Interrupted;
                self.last_error = Some("小剧情播放已中断，已发生的内容不会自动重播".into());
            },
            StoryPhase::Ready | StoryPhase::Transition if self.candidate.is_none() => {
                self.phase = StoryPhase::Idle;
            },
            _ => {},
        }
    }

    pub fn abandon(&mut self) {
        self.phase = StoryPhase::Idle;
        self.candidate = None;
        self.request_id = None;
        self.completed_rounds = 0;
        self.previous_role_id = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionAction {
    Wait,
    Guide,
    Enter,
    Abandon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionDecision {
    pub action: TransitionAction,
    #[serde(default)]
    pub narration: String,
    #[serde(default)]
    pub guidance: String,
    pub reason: String,
}

impl TransitionDecision {
    pub fn validate(&self) -> Result<(), String> {
        if self.reason.trim().is_empty() || self.reason.chars().count() > 500 {
            return Err("衔接判断需要简短理由".into());
        }
        if self.narration.chars().count() > 500 || self.guidance.chars().count() > 800 {
            return Err("衔接旁白或临时引导过长".into());
        }
        if self.action == TransitionAction::Guide {
            if self.narration.trim().is_empty() && self.guidance.trim().is_empty() {
                return Err("铺垫需要旁白或临时引导".into());
            }
        } else if !self.narration.is_empty() || !self.guidance.is_empty() {
            return Err("仅铺垫判断可以附带旁白与临时引导".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoStoryView {
    pub enabled: bool,
    pub interval: u32,
    pub completed_rounds: u32,
    pub phase: StoryPhase,
    pub title: Option<String>,
    pub last_error: Option<String>,
}

impl From<&AutoStoryState> for AutoStoryView {
    fn from(state: &AutoStoryState) -> Self {
        Self {
            enabled: state.enabled,
            interval: state.interval,
            completed_rounds: state.completed_rounds,
            phase: state.phase,
            title: state.candidate.as_ref().map(|c| c.plan.title.clone()),
            last_error: state.last_error.clone(),
        }
    }
}
