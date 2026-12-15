//! 导演使用的舞台事件工具：插入旁白与给出玩家选项。定义在统一工具目录，由上帝 Agent 注册表统一注册。

use async_trait::async_trait;
use serde_json::{Value, json};
use tauri::Manager;

use crate::AppState;
use crate::ai_service::game_system::script_engine::responses::ChoiceItem;
use crate::ai_service::game_system::stage_events::{
    self, ChoiceOutcome, Narration, emit_choice_cleared,
};
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::game_status_handle;
use crate::ai_service::types::ToolDefinition;
use crate::utils::text::split_text_lines;

pub const ADD_NARRATION: &str = "add_narration";
pub const ADD_CHOICES: &str = "add_choices";

/// 导演允许调用的工具集合。
pub const DIRECTOR_TOOLS: &[&str] = &[ADD_NARRATION, ADD_CHOICES];

async fn ensure_stage_free(app: &tauri::AppHandle) -> Result<(), ToolError> {
    let game_status = game_status_handle(app).await;
    let running = game_status.lock().await.script_status.is_some();
    if running {
        return Err(ToolError::Execution(
            "剧本运行中，导演不能插入旁白或选项".to_string(),
        ));
    }
    Ok(())
}

pub struct AddNarration;

#[async_trait]
impl Tool for AddNarration {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            ADD_NARRATION,
            "在当前画面上插入一段旁白，逐行显示并写入对话记录。旁白不是角色台词，也不替玩家做决定。",
            json!({
                "type": "object",
                "properties": {
                    "text": {
                        "type": "string",
                        "description": "旁白正文，可包含多行，每行会单独显示。"
                    }
                },
                "required": ["text"]
            }),
        )
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let app = context.require_app()?;
        ensure_stage_free(&app).await?;

        let text = arguments
            .get("text")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| ToolError::InvalidArguments("add_narration 需要非空的 text".into()))?
            .to_string();
        let lines = split_text_lines(&text).len();

        let game_status = game_status_handle(&app).await;
        let state = app.state::<AppState>();
        stage_events::narrate(
            &app,
            &game_status,
            &state.db,
            Narration {
                text,
                display_name: None,
                duration: None,
                final_on_last: true,
            },
        )
        .await
        .map_err(|e| ToolError::Execution(format!("插入旁白失败: {e}")))?;

        Ok(json!({ "ok": true, "lines": lines }))
    }
}

enum ChoiceEffect {
    PlayerLine { content: String },
}

struct DirectorChoiceOption {
    text: String,
    effects: Vec<ChoiceEffect>,
}

fn parse_choice_options(arguments: &Value) -> Result<Vec<DirectorChoiceOption>, String> {
    let items = arguments
        .get("options")
        .and_then(Value::as_array)
        .ok_or_else(|| "add_choices 需要 options 数组".to_string())?;
    if !(2..=5).contains(&items.len()) {
        return Err("options 需要 2 到 5 个选项".to_string());
    }

    let mut options = Vec::with_capacity(items.len());
    let mut seen = std::collections::HashSet::new();
    for item in items {
        let (text, effects) = match item {
            Value::String(text) => {
                let text = text.trim().to_string();
                let effects = vec![ChoiceEffect::PlayerLine {
                    content: text.clone(),
                }];
                (text, effects)
            },
            Value::Object(obj) => {
                let text = obj
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string();
                let effects = match obj.get("effects") {
                    None | Some(Value::Null) => vec![ChoiceEffect::PlayerLine {
                        content: text.clone(),
                    }],
                    Some(Value::Array(list)) => {
                        let mut effects = Vec::with_capacity(list.len());
                        for effect in list {
                            match effect {
                                Value::Object(effect) => {
                                    let kind = effect
                                        .get("type")
                                        .and_then(Value::as_str)
                                        .unwrap_or("player_line");
                                    if kind != "player_line" {
                                        return Err(format!("不支持的选项效果: {kind}"));
                                    }
                                    let content = effect
                                        .get("content")
                                        .and_then(Value::as_str)
                                        .map(str::trim)
                                        .filter(|content| !content.is_empty())
                                        .ok_or_else(|| {
                                            "player_line 效果需要非空的 content".to_string()
                                        })?;
                                    effects.push(ChoiceEffect::PlayerLine {
                                        content: content.to_string(),
                                    });
                                },
                                _ => return Err("选项效果必须是对象".to_string()),
                            }
                        }
                        effects
                    },
                    Some(_) => return Err("options[].effects 必须是数组或省略".to_string()),
                };
                (text, effects)
            },
            _ => return Err("每个选项必须是文案或对象".to_string()),
        };

        if text.is_empty() {
            return Err("选项显示文案不能为空".to_string());
        }
        if !seen.insert(text.clone()) {
            return Err(format!("选项文案重复: {text}"));
        }
        options.push(DirectorChoiceOption { text, effects });
    }
    Ok(options)
}

pub struct AddChoices;

#[async_trait]
impl Tool for AddChoices {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            ADD_CHOICES,
            "给玩家展示 2 到 5 个可点选的选项，并等待玩家选择。每个选项由显示文案和可选的选中效果组成；\
             省略效果时默认把显示文案作为一句玩家台词；填 player_line 效果可以指定与文案不同的实际台词；\
             效果为空数组则选中后什么也不发生。",
            json!({
                "type": "object",
                "properties": {
                    "options": {
                        "type": "array",
                        "minItems": 2,
                        "maxItems": 5,
                        "description": "玩家可选的选项列表。",
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": {
                                    "type": "string",
                                    "description": "选项显示给玩家的文案。"
                                },
                                "effects": {
                                    "type": "array",
                                    "description": "选中后执行的效果。省略表示默认说一句与 text 相同的玩家台词；空数组表示无效果。",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "type": {
                                                "type": "string",
                                                "enum": ["player_line"],
                                                "description": "效果类型，目前只有 player_line。"
                                            },
                                            "content": {
                                                "type": "string",
                                                "description": "玩家实际说出的台词内容。"
                                            }
                                        },
                                        "required": ["type", "content"]
                                    }
                                }
                            },
                            "required": ["text"]
                        }
                    }
                },
                "required": ["options"]
            }),
        )
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    fn waits_for_user(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let app = context.require_app()?;
        ensure_stage_free(&app).await?;
        let options = parse_choice_options(&arguments).map_err(ToolError::InvalidArguments)?;

        let choices: Vec<ChoiceItem> = options
            .iter()
            .map(|option| ChoiceItem {
                text: option.text.clone(),
                disabled: false,
                reason: None,
            })
            .collect();

        let Some(cancel) = context.cancel.clone() else {
            return Err(ToolError::Execution("缺少取消令牌".to_string()));
        };
        let game_status = game_status_handle(&app).await;
        let rx = stage_events::present_choice(&game_status, &app, choices, false, Some(0.0), true)
            .await
            .map_err(|e| ToolError::Execution(e.to_string()))?;

        let outcome = tokio::select! {
            _ = cancel.cancelled() => {
                stage_events::cancel_pending_choice(&game_status).await;
                emit_choice_cleared(&app);
                return Err(ToolError::Execution("已停止等待选择".to_string()));
            }
            result = rx => result.map_err(|_| ToolError::Execution("选择通道已关闭".to_string()))?,
        };

        let ChoiceOutcome::Option { index, text } = outcome else {
            return Err(ToolError::Execution("导演选项不接受自由输入".to_string()));
        };
        let Some(option) = options.get(index) else {
            return Err(ToolError::Execution("所选选项不存在".to_string()));
        };

        let db = app.state::<AppState>().db.clone();
        let mut applied = Vec::new();
        for effect in &option.effects {
            match effect {
                ChoiceEffect::PlayerLine { content } => {
                    stage_events::player_line(&app, &game_status, &db, content, None, None, true)
                        .await
                        .map_err(|e| ToolError::Execution(format!("显示玩家台词失败: {e}")))?;
                    applied.push(json!({ "type": "player_line", "content": content }));
                },
            }
        }

        Ok(json!({
            "ok": true,
            "selected": text,
            "effects": applied,
        }))
    }
}
