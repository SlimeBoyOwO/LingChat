use async_trait::async_trait;
use serde_json::{Value, json};
use tauri::Manager;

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
    "chapter_end",
    "choices",
    "set_variable",
    "free_dialogue",
    "input",
    "dialogue",
    "modify_character",
    "player",
    "present_pic",
    "unlock_achievement",
];

pub struct SubmitStory;

fn story_event_schema() -> Value {
    json!({
        "type": "object", "required": ["type"],
        "properties": {"type": {"type": "string", "enum": STORY_EVENTS}},
        "additionalProperties": true
    })
}

#[async_trait]
impl Tool for SubmitStory {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SUBMIT_STORY,
            "提交待演出的小剧本；仅检查和返回草案，不播放、不写人物记忆。",
            json!({
                "type": "object", "required": ["title", "opening", "outline", "events"],
                "properties": {
                    "title": {"type": "string"},
                    "outline": {"type": "string", "description": "给用户查看的简短剧情大纲，概述发展与可能的选择，不把玩家尚未做出的选择写成事实。"},
                    "opening": {"type": "string", "description": "简短开场要求：地点、在场角色、必要前提、希望引出的情境。"},
                    "events": {"type": "array", "items": story_event_schema(), "description": "约十个剧本事件。每项必须有 type，其他事件字段与 type 放在同一层。"},
                    "chapters": {"type": "object", "additionalProperties": {"type": "array", "items": story_event_schema()}, "description": "可选后续章节，events 为 intro 开场；章节跳转只允许本候选内的章节或 end。"},
                    "roles": {"type": "object", "additionalProperties": {"type": "integer"}, "description": "角色别名到现有 role_id 的映射；MAIN 保留给当前聊天角色，不要重复创建角色。"},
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
            || plan.outline.trim().is_empty()
            || plan.outline.chars().count() > 2000
            || plan.events.is_empty()
            || plan.events.len() > 24
        {
            return Err(ToolError::InvalidArguments(
                "需要标题、简短开场、2000 字以内的大纲及 1—24 个事件，建议约十个".into(),
            ));
        }
        let app = context.require_app()?;
        for (alias, role_id) in &plan.roles {
            if alias.trim().is_empty() || alias == "MAIN" || *role_id <= 0 {
                return Err(ToolError::InvalidArguments(
                    "角色别名不能为空或 MAIN，角色 ID 必须为正数".into(),
                ));
            }
            let role = crate::db::managers::role_repo::RoleRepo::get_role_by_id(
                &app.state::<crate::AppState>().db,
                *role_id,
            )
            .await
            .map_err(|error| ToolError::InvalidArguments(error.to_string()))?;
            if !role.is_some_and(|role| {
                matches!(
                    role.role_type,
                    crate::db::entities::role::RoleType::Main
                        | crate::db::entities::role::RoleType::Npc
                )
            }) {
                return Err(ToolError::InvalidArguments(format!(
                    "角色 {alias} 不存在或不是可演出角色"
                )));
            }
        }
        plan.validate_chapters()
            .map_err(ToolError::InvalidArguments)?;
        for (chapter, events) in std::iter::once(("intro", &mut plan.events)).chain(
            plan.chapters
                .iter_mut()
                .map(|(key, events)| (key.as_str(), events)),
        ) {
            for (index, event) in events.iter_mut().enumerate() {
                let location = format!("章节 {chapter} 第 {} 个事件", index + 1);
                let invalid =
                    |message: String| ToolError::InvalidArguments(format!("{location}：{message}"));
                let kind = event
                    .get("type")
                    .and_then(Value::as_str)
                    .filter(|kind| !kind.trim().is_empty())
                    .ok_or_else(|| invalid("缺少有效的 type，事件字段须平铺在同一个对象中".into()))?
                    .to_string();
                if !STORY_EVENTS.contains(&kind.as_str()) {
                    return Err(invalid(format!("自动小剧本尚不支持事件 {kind}")));
                }
                let mut arguments = event.clone();
                arguments.as_object_mut().unwrap().remove("type");
                let condition = arguments.as_object_mut().unwrap().remove("condition");
                if condition.as_ref().is_some_and(|value| !value.is_string()) {
                    return Err(invalid("事件 condition 必须为字符串".into()));
                }
                if matches!(
                    kind.as_str(),
                    "ai_dialogue" | "free_dialogue" | "dialogue" | "modify_character"
                ) {
                    let name = arguments
                        .get("character")
                        .and_then(Value::as_str)
                        .unwrap_or("MAIN");
                    if name != "MAIN" && !plan.roles.contains_key(name) {
                        return Err(invalid(format!("角色 {name} 未在 roles 中绑定")));
                    }
                    if arguments.get("character").is_none() {
                        arguments["character"] = json!("MAIN");
                    }
                }
                *event = validate_event(&kind, &arguments, &app)
                    .await
                    .map_err(|error| invalid(error.to_string()))?;
                if let Some(condition) = condition {
                    event["condition"] = condition;
                }
                validate_conditions(event).map_err(&invalid)?;
                validate_actions(event).map_err(invalid)?;
            }
        }
        Ok(json!({"ok": true, "plan": plan}))
    }
}

pub(super) fn validate_conditions(event: &Value) -> Result<(), String> {
    let syntax =
        regex::Regex::new(r#"^\w+(?:\s*(?:==|!=)\s*(?:"[^"]*"|'[^']*'|[^<>=!&|()+*/]+))?$"#)
            .map_err(|error| error.to_string())?;
    for condition in std::iter::once(event.get("condition")).flatten().chain(
        event
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|option| option.get("condition")),
    ) {
        let text = condition.as_str().ok_or("condition 必须为字符串")?.trim();
        if !text.is_empty() && !syntax.is_match(text) {
            return Err(format!(
                "不支持的条件 {text}；仅支持变量、变量 == 值、变量 != 值，文本值可用引号包裹"
            ));
        }
    }
    if let Some(rounds) = event.get("max_rounds")
        && rounds
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .is_none()
    {
        return Err("max_rounds 必须为 32 位整数；非正数表示不限轮数".into());
    }
    Ok(())
}

pub(super) fn validate_actions(event: &Value) -> Result<(), String> {
    use crate::ai_service::game_system::script_engine::utils::script_function::parse_variable_action;
    let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
    if !matches!(kind, "choices" | "set_variable") {
        return Ok(());
    }
    let options = event
        .get("options")
        .and_then(Value::as_array)
        .filter(|options| !options.is_empty())
        .ok_or("选项或赋值组不能为空")?;
    let allow_free = event.get("allow_free").and_then(Value::as_bool) == Some(true);
    let mut texts = std::collections::HashSet::new();
    for (index, option) in options.iter().enumerate() {
        if kind == "choices" {
            let text = option.get("text").and_then(Value::as_str).unwrap_or("");
            if text.trim().is_empty() {
                if !allow_free || index + 1 != options.len() {
                    return Err("无文案选项只能作为允许自由输入时的最后兜底".into());
                }
            } else if !texts.insert(text) {
                return Err("选项文案不能重复".into());
            }
        }
        let actions = option.get("actions").and_then(Value::as_array);
        if kind == "set_variable" && actions.is_none_or(|items| items.is_empty()) {
            return Err("赋值组需要非空 actions".into());
        }
        for action in actions.into_iter().flatten() {
            let content = action
                .get("content")
                .and_then(Value::as_str)
                .ok_or("动作需要 content")?;
            match action.get("type").and_then(Value::as_str) {
                Some("set_var") => {
                    parse_variable_action(content).map_err(|error| error.to_string())?;
                },
                Some("add_line") => {
                    return Err("自动小剧本会记录玩家的真实选择，请移除 add_line 动作".into());
                },
                _ => return Err(format!("{kind} 包含不支持的动作")),
            }
        }
    }
    Ok(())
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
