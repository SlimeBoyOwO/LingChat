use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_STORY_EVENTS: usize = 50;
pub const MAX_STORY_CHAPTERS: usize = 12;
pub const MAX_TRANSITION_TURNS: u32 = 5;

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
    #[serde(default)]
    pub outline: String,
    #[serde(default)]
    pub transition_guide: String,
    #[serde(default)]
    pub entry_narration: String,
    pub events: Vec<Value>,
    #[serde(default)]
    pub chapters: std::collections::BTreeMap<String, Vec<Value>>,
    #[serde(default)]
    pub roles: std::collections::BTreeMap<String, i32>,
}

impl StoryPlan {
    pub fn chapter(&self, key: &str) -> Option<&[Value]> {
        if key == "intro" {
            Some(&self.events)
        } else {
            self.chapters.get(key).map(Vec::as_slice)
        }
    }

    pub fn validate_chapters(&self) -> Result<(), String> {
        let count = self.events.len() + self.chapters.values().map(Vec::len).sum::<usize>();
        if self.events.is_empty()
            || count > MAX_STORY_EVENTS
            || self.chapters.len() > MAX_STORY_CHAPTERS
        {
            return Err(format!(
                "小剧情需要非空开场，所有章节合计最多 {MAX_STORY_EVENTS} 个事件及 {MAX_STORY_CHAPTERS} 个后续章节；当前共 {count} 个事件"
            ));
        }
        for (key, events) in &self.chapters {
            if key.is_empty() || matches!(key.as_str(), "intro" | "end") || events.is_empty() {
                return Err(format!("章节 {key} 为空或使用了保留名称"));
            }
        }
        for event in self.events.iter().chain(self.chapters.values().flatten()) {
            if event.get("type").and_then(Value::as_str) != Some("chapter_end") {
                continue;
            }
            let end_type = event
                .get("end_type")
                .and_then(Value::as_str)
                .unwrap_or("linear");
            if matches!(end_type, "branching" | "ai_judged") {
                let options = event
                    .get("options")
                    .and_then(Value::as_array)
                    .filter(|options| !options.is_empty())
                    .ok_or("分支结束需要非空选项")?;
                for option in options {
                    if option.get("next").and_then(Value::as_str).is_none() {
                        return Err("每个章节分支需要字符串 next".into());
                    }
                    if end_type == "ai_judged"
                        && option
                            .get("name")
                            .and_then(Value::as_str)
                            .is_none_or(|name| name.trim().is_empty())
                    {
                        return Err("AI 判断分支需要非空 name".into());
                    }
                }
            }
            let targets = [event.get("next"), event.get("next_chapter")]
                .into_iter()
                .flatten()
                .chain(
                    event
                        .get("options")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|option| option.get("next")),
                );
            for target in targets {
                let key = target.as_str().ok_or("章节目标必须是字符串")?;
                if key != "end" && self.chapter(key).is_none() {
                    return Err(format!("章节目标 {key} 不在当前小剧情中"));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryCandidate {
    pub id: String,
    pub plan: StoryPlan,
    pub transition_turns: u32,
    #[serde(default)]
    pub transition_start: Option<usize>,
    pub narrations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryProgress {
    pub chapter: String,
    pub completed_events: usize,
    pub vars: serde_json::Map<String, Value>,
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
    pub notice: Option<String>,
    pub previous_role_id: Option<i32>,
    pub progress: Option<StoryProgress>,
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
            notice: None,
            previous_role_id: None,
            progress: None,
        }
    }
}

impl AutoStoryState {
    pub fn complete_round(&mut self) -> bool {
        if !self.enabled || self.phase != StoryPhase::Idle {
            return false;
        }
        self.completed_rounds = self.completed_rounds.saturating_add(1);
        if self.completed_rounds < self.interval {
            return false;
        }
        self.completed_rounds = 0;
        self.phase = StoryPhase::Generating;
        true
    }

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
        self.progress = None;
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
        if self.narration.chars().count() > 2000 || self.guidance.chars().count() > 800 {
            return Err("衔接旁白或临时引导过长".into());
        }
        if self.action == TransitionAction::Guide {
            if self.narration.trim().is_empty() && self.guidance.trim().is_empty() {
                return Err("铺垫需要旁白或临时引导".into());
            }
        } else if self.action != TransitionAction::Enter
            && (!self.narration.is_empty() || !self.guidance.is_empty())
        {
            return Err("仅 guide 或 enter 可以附带公开旁白与临时引导".into());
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
    pub opening: Option<String>,
    pub outline: Option<String>,
    pub notice: Option<String>,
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
            opening: state.candidate.as_ref().map(|c| c.plan.opening.clone()),
            outline: state.candidate.as_ref().map(|c| c.plan.outline.clone()),
            notice: state.notice.clone(),
            last_error: state.last_error.clone(),
        }
    }
}
