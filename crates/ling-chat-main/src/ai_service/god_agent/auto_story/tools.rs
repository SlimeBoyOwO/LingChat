use async_trait::async_trait;
use serde_json::{Value, json};

use crate::ai_service::god_agent::director::event_tools::validate_event;
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::types::ToolDefinition;

use super::model::{StoryPlan, TransitionDecision};

pub const SUBMIT_STORY: &str = "submit_director_story";
pub const SUBMIT_TRANSITION: &str = "submit_story_transition";
pub const STORY_EVENTS: &[&str] = &[
    "narration",
    "background",
    "music",
    "ambient",
    "sound",
    "background_effect",
    "ai_dialogue",
];

pub struct SubmitStory;

#[async_trait]
impl Tool for SubmitStory {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SUBMIT_STORY,
            "提交待演出的小剧本；仅检查和返回草案，不播放、不写人物记忆。",
            json!({
                "type": "object", "required": ["title", "opening", "events"],
                "properties": {
                    "title": {"type": "string"},
                    "opening": {"type": "string", "description": "简短开场要求：地点、在场角色、必要前提、希望引出的情境。"},
                    "events": {"type": "array", "items": {"type": "object"}, "description": "约十个剧本事件，字段按提供的事件字典填写。"},
                },
                "additionalProperties": false,
            }),
        )
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let mut plan: StoryPlan = serde_json::from_value(arguments)
            .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
        if plan.title.trim().is_empty()
            || plan.title.chars().count() > 100
            || plan.opening.trim().is_empty()
            || plan.opening.chars().count() > 1200
            || plan.events.is_empty()
            || plan.events.len() > 24
        {
            return Err(ToolError::InvalidArguments(
                "需要标题、简短开场及 1—24 个事件，建议约十个".into(),
            ));
        }
        let app = context.require_app()?;
        for event in &mut plan.events {
            let kind = event
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if !STORY_EVENTS.contains(&kind.as_str()) {
                return Err(ToolError::InvalidArguments(format!(
                    "自动小剧本尚不支持事件 {kind}"
                )));
            }
            let mut arguments = event.clone();
            arguments.as_object_mut().unwrap().remove("type");
            if kind == "ai_dialogue" {
                if arguments
                    .get("character")
                    .and_then(Value::as_str)
                    .is_some_and(|name| name != "MAIN")
                {
                    return Err(ToolError::InvalidArguments(
                        "当前精简版 AI 对话角色请使用 MAIN".into(),
                    ));
                }
                arguments["character"] = json!("MAIN");
            }
            *event = validate_event(&kind, &arguments, &app).await?;
        }
        Ok(json!({"ok": true, "plan": plan}))
    }
}

pub struct SubmitTransition;

#[async_trait]
impl Tool for SubmitTransition {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SUBMIT_TRANSITION,
            "提交本轮衔接判断；不直接修改舞台。",
            json!({
                "type": "object", "required": ["action", "reason"],
                "properties": {
                    "action": {"type": "string", "enum": ["wait", "guide", "enter", "abandon"]},
                    "narration": {"type": "string", "description": "guide 时可选：确实在当前现场发生、可以向用户展示的简短旁白。"},
                    "guidance": {"type": "string", "description": "guide 时可选：仅供本轮人物回应参考的临时要求，不能替玩家行动或回答。"},
                    "reason": {"type": "string"},
                },
                "additionalProperties": false,
            }),
        )
    }

    async fn execute(
        &self,
        _context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let decision: TransitionDecision = serde_json::from_value(arguments)
            .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
        decision.validate().map_err(ToolError::InvalidArguments)?;
        Ok(json!({"ok": true, "decision": decision}))
    }
}
