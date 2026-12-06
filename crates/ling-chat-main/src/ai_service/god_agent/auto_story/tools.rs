use async_trait::async_trait;
use serde_json::{Value, json};
use tauri::Manager;

use crate::ai_service::god_agent::director::event_tools::{parameters_of, prepare_event_data};
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::types::ToolDefinition;

use super::model::{MAX_STORY_EVENTS, StoryPlan, TransitionDecision};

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
    let variants: Vec<_> = crate::ai_service::game_system::script_engine::schema::build_schema()
        .events.iter().filter(|spec| STORY_EVENTS.contains(&spec.type_key)).map(|spec| {
            let mut schema = parameters_of(spec);
            schema["properties"]["type"] = json!({"type": "string", "enum": [spec.type_key]});
            schema["properties"]["condition"] = json!({"type": "string", "description": "可选执行条件：变量、变量 == 值或变量 != 值；文本值可用引号包裹。"});
            schema["required"].as_array_mut().unwrap().push(json!("type"));
            if schema["properties"].get("character").is_some() {
                schema["properties"]["character"]["description"] = json!("MAIN 表示当前聊天角色，省略时使用 MAIN；其他值必须是 roles 中绑定的别名。");
                schema["required"].as_array_mut().unwrap().retain(|key| key != "character");
            }
            if let Some(action) = schema.pointer_mut("/properties/options/items/properties/actions/items/properties/type") {
                *action = json!({"type": "string", "enum": ["set_var"], "description": "实际选项由播放器记录；动作仅用于修改变量，不代写玩家台词。"});
                schema["properties"]["options"]["items"]["properties"]["actions"]["items"]["properties"]["content"]["description"] = json!("变量表达式，例如 topic = quiet、count += 1。");
            }
            schema
        }).collect();
    json!({
        "type": "object", "required": ["type"],
        "properties": {"type": {"type": "string", "enum": STORY_EVENTS}},
        "anyOf": variants
    })
}

fn story_text(description: &str, limit: usize) -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": limit, "description": description})
}

#[async_trait]
impl Tool for SubmitStory {
    fn timeout_hint(&self) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(60))
    }

    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SUBMIT_STORY,
            format!(
                "提交完整小剧本草案并校验；开场和全部后续章节合计最多 {MAX_STORY_EVENTS} 个事件。不播放、不写人物记忆；失败后按错误路径修正并重新提交完整草案。"
            ),
            json!({
                "type": "object", "required": ["title", "opening", "outline", "transition_guide", "entry_narration", "events"],
                "properties": {
                    "title": story_text("剧情名称。", 100),
                    "outline": story_text("剧情大纲；概述发展与可能的选择，不把玩家尚未做出的选择写成事实。", 2000),
                    "opening": story_text("开场要求：播放第一幕时的地点、在场角色和必要前提。不要把第一幕即将演出的事情当作进入前提。", 1200),
                    "transition_guide": story_text("引导方向：从当前聊天如何推进到开场，用哪些人物对话和公开旁白补足前提；最多 5 轮，第 5 轮必须用旁白完成过渡并进入，不再等待玩家确认。", 1200),
                    "entry_narration": story_text("备用入场旁白：可直接向玩家展示，叙述玩家和角色的行动、移动及环境过渡，到达第一幕起点。不得写幕后指令或剧本后续分支；引导模型失败时使用。", 2000),
                    "events": {"type": "array", "items": story_event_schema(), "description": format!("非空 intro 开场；与所有后续章节合计最多 {MAX_STORY_EVENTS} 个事件，不必凑满。每项必须有 type，其他事件字段与 type 放在同一层；动态对话当前角色填 MAIN。")},
                    "chapters": {"type": "object", "additionalProperties": {"type": "array", "items": story_event_schema()}, "description": "非空后续章节，键不能是 intro 或 end；章节跳转只允许本候选内的章节或 end。"},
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
        let app = context.require_app()?;
        let plan = validate_plan(
            arguments,
            &app.state::<crate::AppState>().db,
            &crate::api::data_dir(),
        )
        .await?;
        Ok(json!({"ok": true, "plan": plan}))
    }
}

pub(super) async fn validate_plan(
    arguments: Value,
    db: &sea_orm::DatabaseConnection,
    data_dir: &std::path::Path,
) -> Result<StoryPlan, ToolError> {
    let mut plan: StoryPlan = serde_json::from_value(arguments)
        .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
    let mut errors = Vec::new();
    for (alias, role_id) in &plan.roles {
        if alias.trim().is_empty() || alias == "MAIN" || *role_id <= 0 {
            errors.push(format!(
                "roles.{alias}：别名不能为空或 MAIN，角色 ID 必须为正数"
            ));
            continue;
        }
        let role = crate::db::managers::role_repo::RoleRepo::get_role_by_id(db, *role_id)
            .await
            .map_err(|error| ToolError::Execution(format!("读取角色 {alias} 失败：{error}")))?;
        if !role.is_some_and(|role| {
            matches!(
                role.role_type,
                crate::db::entities::role::RoleType::Main
                    | crate::db::entities::role::RoleType::Npc
            )
        }) {
            errors.push(format!("roles.{alias}：角色不存在或不是可演出角色"));
        }
    }
    if let Err(error) = plan.validate_chapters() {
        errors.push(error);
    }
    let schema = crate::ai_service::game_system::script_engine::schema::build_schema();
    for (chapter, events) in std::iter::once(("intro", &mut plan.events)).chain(
        plan.chapters
            .iter_mut()
            .map(|(key, events)| (key.as_str(), events)),
    ) {
        for (index, event) in events.iter_mut().enumerate() {
            let location = format!("章节 {chapter} 第 {} 个事件", index + 1);
            let kind = event["type"].as_str().unwrap_or_default();
            let spec = schema
                .events
                .iter()
                .find(|spec| spec.type_key == kind)
                .ok_or_else(|| {
                    ToolError::InvalidArguments(format!("{location}：未知事件 {kind}"))
                })?;
            if spec.fields.iter().any(|field| field.key == "character") {
                let name = event
                    .get("character")
                    .and_then(Value::as_str)
                    .unwrap_or("MAIN");
                if name != "MAIN" && !plan.roles.contains_key(name) {
                    errors.push(format!("{location}：角色 {name} 未在 roles 中绑定"));
                }
                if event.get("character").is_none() {
                    event["character"] = json!("MAIN");
                }
            }
            match prepare_event_data(spec, event, data_dir, None) {
                Ok(prepared) => *event = prepared,
                Err(error) => errors.push(format!("{location}：{error}")),
            }
            for result in [validate_conditions(event), validate_actions(event)] {
                if let Err(error) = result {
                    errors.push(format!("{location}：{error}"));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(plan)
    } else {
        Err(ToolError::InvalidArguments(errors.join("\n")))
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
            parse_variable_action(action["content"].as_str().unwrap_or_default())
                .map_err(|error| error.to_string())?;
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
                "type": "object", "required": ["action"],
                "properties": {
                    "action": {"type": "string", "enum": ["wait", "guide", "enter", "abandon"]},
                    "narration": {"type": "string", "description": "guide 或 enter 时可用，最多 2000 字；玩家和人物共同看到的公开旁白，可以叙述双方合理行动、移动与场景过渡。第 5 轮必须用充分旁白完成入场。wait/abandon 时省略或留空。"},
                    "guidance": {"type": "string", "description": "guide 或 enter 时可用，最多 800 字；只给人物本轮看的推进方向，不展示给玩家。进入时简短承接已发生的旁白，不再提出确认或新前提。wait/abandon 时省略或留空。"},
                    "reason": {"type": "string", "description": "可选简短理由，说明缺少什么或为何进入；仅用于状态展示。"},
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
        let mut decision: TransitionDecision = serde_json::from_value(arguments)
            .map_err(|e| ToolError::InvalidArguments(e.to_string()))?;
        decision.normalize().map_err(ToolError::InvalidArguments)?;
        Ok(json!({"ok": true, "decision": decision}))
    }
}
