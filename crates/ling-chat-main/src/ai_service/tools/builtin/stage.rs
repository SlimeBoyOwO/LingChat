//! 导演使用的舞台事件工具，由上帝 Agent 注册表统一注册。

use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tauri::Manager;

use super::background_effect::resolve_effect;
use super::music::{SEARCH_MUSIC, all_music};
use super::rank_texts_by_embedding;
use super::scene::{scene_summaries, switch_scene_by};
use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::script_engine::events::known_effects;
use crate::ai_service::game_system::script_engine::responses::ChoiceItem;
use crate::ai_service::game_system::stage_events::{
    self, ChoiceOutcome, Dialogue, DialogueOptions, FreeDialogue, Narration, emit_choice_cleared,
};
use crate::ai_service::game_system::world_actions::{self, EffectOrigin};
use crate::ai_service::message_system::generator::GeneratorSource;
use crate::ai_service::tools::executor::{
    GENERATION_TOOL_TIMEOUT, Tool, ToolContext, ToolError, ToolResult,
};
use crate::ai_service::tools::game_status_handle;
use crate::ai_service::types::ToolDefinition;
use crate::utils::text::split_text_lines;

pub const ADD_NARRATION: &str = "add_narration";
pub const ADD_CHOICES: &str = "add_choices";
pub const SEARCH_SCENES: &str = "search_scenes";
pub const SET_SCENE: &str = "set_scene";
pub const SET_WEATHER: &str = "set_weather";
pub const SET_PARTICLE: &str = "set_particle";
pub const PLAY_MUSIC: &str = "play_music";
pub const AI_DIALOGUE: &str = "ai_dialogue";
pub const FREE_DIALOGUE: &str = "free_dialogue";

/// 导演允许调用的工具集合。
pub const DIRECTOR_TOOLS: &[&str] = &[
    ADD_NARRATION,
    ADD_CHOICES,
    SEARCH_SCENES,
    SET_SCENE,
    SET_WEATHER,
    SET_PARTICLE,
    SEARCH_MUSIC,
    PLAY_MUSIC,
    AI_DIALOGUE,
    FREE_DIALOGUE,
];

async fn ensure_stage_free(app: &tauri::AppHandle) -> Result<(), ToolError> {
    let game_status = game_status_handle(app).await;
    let running = game_status.lock().await.script_status.is_some();
    if running {
        return Err(ToolError::Execution(
            "剧本运行中，导演不能插入舞台事件".to_string(),
        ));
    }
    Ok(())
}

fn check_director_role(gs: &GameStatus, role_id: i32) -> anyhow::Result<()> {
    anyhow::ensure!(
        gs.script_status.is_none(),
        "剧本运行中，导演不能插入舞台事件"
    );
    anyhow::ensure!(
        gs.present_role_ids.contains(&role_id) && !gs.role_manager.is_player_sender(Some(role_id)),
        "请选择在场的非玩家角色，角色 ID {role_id} 不可用"
    );
    Ok(())
}

async fn director_dialogue(
    context: &ToolContext,
    arguments: &Value,
    source: GeneratorSource,
) -> Result<Dialogue, ToolError> {
    let app = context.require_app()?;
    let role_id = arguments["role_id"]
        .as_i64()
        .and_then(|id| i32::try_from(id).ok())
        .ok_or_else(|| ToolError::InvalidArguments("需要在场角色的 role_id".into()))?;
    let cancel = context
        .cancel
        .clone()
        .ok_or_else(|| ToolError::Execution("缺少取消令牌".into()))?;
    let game_status = game_status_handle(&app).await;
    Dialogue::new(
        &app,
        &game_status,
        role_id,
        source,
        false,
        cancel.child_token(),
        DialogueOptions {
            validate_role: Some(check_director_role),
            temporary_prompt: true,
            require_reply: true,
        },
    )
    .await
    .map_err(|e| ToolError::Execution(e.to_string()))
}

pub struct AiDialogue;

#[async_trait]
impl Tool for AiDialogue {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            AI_DIALOGUE,
            "让一名在场角色根据当前剧情自行发言一次，无需等待玩家输入。需要玩家接话时再调用 free_dialogue。",
            json!({
                "type": "object",
                "properties": {
                    "role_id": {"type": "integer", "description": "在场角色名旁方括号中的 ID，不能选玩家"},
                    "prompt": {"type": "string", "description": "仅本轮生效的剧情演绎提示，不代写角色台词"}
                },
                "required": ["role_id"],
                "additionalProperties": false
            }),
        )
    }

    fn timeout_hint(&self) -> Option<Duration> {
        Some(GENERATION_TOOL_TIMEOUT)
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let dialogue =
            director_dialogue(context, &arguments, GeneratorSource::ScriptAiDialogue).await?;
        let replies = dialogue
            .generate_one_turn(None, arguments["prompt"].as_str().filter(|s| !s.is_empty()))
            .await
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(json!({"ok": true, "role_id": arguments["role_id"], "replies": replies}))
    }
}

pub struct FreeDialogueTool;

#[async_trait]
impl Tool for FreeDialogueTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            FREE_DIALOGUE,
            "让玩家先输入，再由指定角色回复。达到轮数或玩家输入含结束词时，角色回复最后一轮后返回。",
            json!({
                "type": "object",
                "properties": {
                    "role_id": {"type": "integer", "description": "在场的非玩家角色 ID"},
                    "hint": {"type": "string", "description": "等待玩家输入时显示的提示"},
                    "max_rounds": {"type": "integer", "description": "正数为轮数上限，1 表示只等玩家回答一次。非正数须提供结束词"},
                    "end_line": {"type": "string", "description": "玩家输入中包含此词时提前收尾"},
                    "prompt": {"type": "string", "description": "非最后一轮的剧情演绎提示"},
                    "end_prompt": {"type": "string", "description": "最后一轮的剧情演绎提示，只有一轮时也用此项"}
                },
                "required": ["role_id", "hint", "max_rounds"],
                "additionalProperties": false
            }),
        )
    }

    fn waits_for_user(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let hint = arguments["hint"]
            .as_str()
            .ok_or_else(|| ToolError::InvalidArguments("需要输入提示 hint".into()))?;
        let max_rounds = arguments["max_rounds"]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .ok_or_else(|| ToolError::InvalidArguments("max_rounds 必须为整数".into()))?;
        let end_line = arguments["end_line"]
            .as_str()
            .filter(|s| !s.trim().is_empty());
        if max_rounds <= 0 && end_line.is_none() {
            return Err(ToolError::InvalidArguments(
                "不限轮数时必须提供结束词 end_line".into(),
            ));
        }
        let dialogue =
            director_dialogue(context, &arguments, GeneratorSource::ScriptFreeDialogue).await?;
        let options = FreeDialogue {
            hint,
            max_rounds,
            end_line,
            prompt: arguments["prompt"].as_str().filter(|s| !s.is_empty()),
            end_prompt: arguments["end_prompt"].as_str().filter(|s| !s.is_empty()),
            duration: None,
            final_on_end: true,
        };
        let outcome =
            stage_events::run_free_dialogue(&dialogue, options, Some(GENERATION_TOOL_TIMEOUT))
                .await
                .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(json!({
            "ok": true,
            "role_id": arguments["role_id"],
            "rounds": outcome.rounds,
            "last_input": outcome.last_input,
            "replies": outcome.replies,
        }))
    }
}

pub struct PlayMusic;

#[async_trait]
impl Tool for PlayMusic {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            PLAY_MUSIC,
            "播放曲库中指定的背景音乐。已知曲名可直接播放，按氛围选曲时先用 search_music 检索。",
            json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "曲目显示名或不带扩展名的文件名"},
                    "playbackSpeed": {"type": "number", "description": "播放倍速，1 为原速，建议 0.5 到 2"}
                },
                "required": ["name"],
                "additionalProperties": false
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
        let name = arguments["name"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| ToolError::InvalidArguments("play_music 需要非空的 name".into()))?;
        let speed = arguments.get("playbackSpeed").and_then(Value::as_f64);
        if speed.is_some_and(|s| s <= 0.0 || s > 4.0) {
            return Err(ToolError::InvalidArguments(
                "playbackSpeed 必须大于 0 且不超过 4".into(),
            ));
        }

        let entries = all_music(&app).await;
        let mut matches = entries.into_iter().filter(|track| track.matches_name(name));
        let track = matches
            .next()
            .ok_or_else(|| ToolError::Execution(format!("曲库里没有「{name}」")))?;
        if matches.next().is_some() {
            return Err(ToolError::Execution(format!(
                "曲库中有多首「{name}」，请指定唯一曲名"
            )));
        }

        let game_status = game_status_handle(&app).await;
        stage_events::play_music(&app, &game_status, track.url, speed, None, true)
            .await
            .map_err(|e| ToolError::Execution(format!("发送音乐事件失败: {e}")))?;
        Ok(json!({"ok": true, "name": track.label}))
    }
}

pub struct AddNarration;

#[async_trait]
impl Tool for AddNarration {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            ADD_NARRATION,
            "在当前画面上插入一段旁白，逐行显示并写入对话记录。旁白不是角色台词，也不替玩家做决定。旁白台词直接输入正文，不需要{}符号",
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
            "给玩家展示 2 到 5 个可点选的选项，并等待玩家选择。默认允许玩家自由输入（allow_free 为 true），\
             自由输入会直接作为一句玩家台词；设为 false 则只能从选项中选择。\
             每个选项由显示文案和可选的选中效果组成；\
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
                    },
                    "allow_free": {
                        "type": "boolean",
                        "description": "是否允许玩家自由输入，默认 true；自由输入会直接作为一句玩家台词。"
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
        let allow_free = arguments
            .get("allow_free")
            .and_then(|value| match value {
                Value::Bool(flag) => Some(*flag),
                Value::String(text) => Some(text != "false"),
                _ => None,
            })
            .unwrap_or(true);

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
        let rx =
            stage_events::present_choice(&game_status, &app, choices, allow_free, Some(0.0), true)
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

        let db = app.state::<AppState>().db.clone();
        let mut applied = Vec::new();
        let selected = match outcome {
            ChoiceOutcome::Option { index, text } => {
                let Some(option) = options.get(index) else {
                    return Err(ToolError::Execution("所选选项不存在".to_string()));
                };
                for effect in &option.effects {
                    match effect {
                        ChoiceEffect::PlayerLine { content } => {
                            stage_events::player_line(
                                &app,
                                &game_status,
                                &db,
                                content,
                                None,
                                None,
                                true,
                            )
                            .await
                            .map_err(|e| ToolError::Execution(format!("显示玩家台词失败: {e}")))?;
                            applied.push(json!({ "type": "player_line", "content": content }));
                        },
                    }
                }
                text
            },
            ChoiceOutcome::FreeInput(input) => {
                stage_events::player_line(&app, &game_status, &db, &input, None, None, true)
                    .await
                    .map_err(|e| ToolError::Execution(format!("显示玩家台词失败: {e}")))?;
                applied.push(json!({ "type": "player_line", "content": &input }));
                input
            },
        };

        Ok(json!({
            "ok": true,
            "selected": selected,
            "effects": applied,
        }))
    }
}

/// 场景检索最多返回的候选数。
const SCENE_RAG_TOP_K: usize = 10;

pub struct SearchScenes;

#[async_trait]
impl Tool for SearchScenes {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SEARCH_SCENES,
            "按地点、氛围、环境特征检索场景库，返回最匹配场景的 id、名称、描述与背景图。\
             不确定该切换到哪里时先调用本工具，再用返回的场景 id 或名称切换。",
            json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "想要的场景特征，例如「夜晚的樱花树下」「热闹的游乐园」"
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples([
            "有什么适合现在去的地方",
            "找一个下雨的场景",
            "附近有没有安静的地方",
        ])
    }

    /// 首次检索要嵌入整个场景库的描述，默认 2 秒不够。
    fn timeout_hint(&self) -> Option<Duration> {
        Some(Duration::from_secs(10))
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let query = arguments
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if query.is_empty() {
            return Err(ToolError::InvalidArguments(
                "search_scenes 需要非空的 query".into(),
            ));
        }
        let app = context.require_app()?;
        let scenes = scene_summaries()?;
        if scenes.is_empty() {
            return Ok(json!({
                "ok": true,
                "scenes": [],
                "note": "场景库里还没有可用场景。",
            }));
        }
        let hits = if scenes.len() <= SCENE_RAG_TOP_K {
            scenes
        } else {
            let texts: Vec<String> = scenes
                .iter()
                .map(|scene| {
                    let name = scene["name"].as_str().unwrap_or("").trim();
                    let description = scene["description"].as_str().unwrap_or("").trim();
                    if description.is_empty() {
                        name.to_string()
                    } else {
                        format!("{name}：{description}")
                    }
                })
                .collect();
            match rank_texts_by_embedding(&app, &query, &texts, SCENE_RAG_TOP_K).await {
                Some(indices) => indices
                    .into_iter()
                    .filter_map(|i| scenes.get(i).cloned())
                    .collect(),
                None => scenes,
            }
        };
        Ok(json!({ "ok": true, "scenes": hits }))
    }
}

pub struct SetScene;

#[async_trait]
impl Tool for SetScene {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            SET_SCENE,
            "切换当前场景，把舞台背景切到目标场景。先用 search_scenes 查询可用场景；\
             可传场景 ID 或场景名称，至少传一个。",
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string", "description": "场景 ID"},
                    "name": {"type": "string", "description": "场景名称"}
                },
                "additionalProperties": false
            }),
        )
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let app = context.require_app()?;
        ensure_stage_free(&app).await?;
        let id = arguments
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let name = arguments
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if id.is_none() && name.is_none() {
            return Err(ToolError::InvalidArguments(
                "set_scene 需要提供 id 或 name".into(),
            ));
        }
        let scene_id = switch_scene_by(&app, id, name).await?;
        Ok(json!({"ok": true, "scene_id": scene_id}))
    }
}

pub struct SetWeather;

#[async_trait]
impl Tool for SetWeather {
    fn definition(&self) -> ToolDefinition {
        let names = known_effects::WEATHER_EFFECTS.join(" / ");
        ToolDefinition::new(
            SET_WEATHER,
            format!(
                "设置天气层特效，营造雨雪雾等天气氛围。可选值：{names}；传 None 清除当前天气。\
                 名称大小写不敏感。"
            ),
            json!({
                "type": "object",
                "properties": {
                    "effect": {"type": "string", "description": "天气特效名，必须是以上列表中的一个，或用 None 清除"},
                    "duration": {"type": "number", "description": "持续秒数；不填则一直持续"}
                },
                "required": ["effect"],
                "additionalProperties": false
            }),
        )
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let app = context.require_app()?;
        ensure_stage_free(&app).await?;
        let raw = arguments
            .get("effect")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::InvalidArguments("set_weather 需要 effect".into()))?;
        let effect = resolve_effect(raw, known_effects::WEATHER_EFFECTS)?;
        let duration = arguments.get("duration").and_then(Value::as_f64);
        world_actions::apply_effect(&app, EffectOrigin::AiWeather, &effect, duration).await;
        tracing::info!("[Director] 设置天气: {effect}");
        Ok(json!({"ok": true, "effect": effect}))
    }
}

pub struct SetParticle;

#[async_trait]
impl Tool for SetParticle {
    fn definition(&self) -> ToolDefinition {
        let allowed: Vec<&str> = known_effects::KNOWN_EFFECTS
            .iter()
            .copied()
            .filter(|name| !known_effects::is_weather_effect(name))
            .collect();
        let names = allowed.join(" / ");
        ToolDefinition::new(
            SET_PARTICLE,
            format!(
                "设置氛围粒子特效。可选值：{names}；传 None 清除当前粒子。\
                 名称大小写不敏感。天气类特效请用 set_weather。"
            ),
            json!({
                "type": "object",
                "properties": {
                    "effect": {"type": "string", "description": "粒子特效名，必须是以上列表中的一个，或用 None 清除"},
                    "duration": {"type": "number", "description": "持续秒数；不填则一直持续"}
                },
                "required": ["effect"],
                "additionalProperties": false
            }),
        )
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let app = context.require_app()?;
        ensure_stage_free(&app).await?;
        let raw = arguments
            .get("effect")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolError::InvalidArguments("set_particle 需要 effect".into()))?;
        let allowed: Vec<&str> = known_effects::KNOWN_EFFECTS
            .iter()
            .copied()
            .filter(|name| !known_effects::is_weather_effect(name))
            .collect();
        let effect = resolve_effect(raw, &allowed)?;
        let duration = arguments.get("duration").and_then(Value::as_f64);
        world_actions::apply_effect(&app, EffectOrigin::AiParticle, &effect, duration).await;
        tracing::info!("[Director] 设置粒子: {effect}");
        Ok(json!({"ok": true, "effect": effect}))
    }
}
