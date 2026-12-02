//! 导演工具注册表与只读工具。
//!
//! 导演有独立注册表，不并入聊天工具注册表——聊天工具走权限矩阵、出现在设置页，
//! 导演工具由导演自己的 LLM 驱动，没有用户侧权限语义。

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::ai_service::game_system::script_engine::events::known_effects::KNOWN_EFFECTS;
use crate::ai_service::game_system::script_engine::schema::{EventSpec, build_schema};
use crate::ai_service::god_agent::director::event_tools::{DIRECTOR_EVENT_TOOLS, EventTool};
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::ToolDefinition;

/// 查现场：当前正在播什么，不是磁盘上有什么。
pub struct DirectorSceneLookup;

#[async_trait]
impl Tool for DirectorSceneLookup {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "director_scene_lookup",
            "查询舞台此刻的状态：模式、背景、背景音乐、氛围、天气、当前发言者、在场角色。\
             这是「现在正在播什么」；想确认某个素材文件是否存在，请改用素材目录查询。",
            json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false}),
        )
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        crate::ai_service::tools::ensure_no_args(&arguments, "director_scene_lookup")
            .map_err(ToolError::Execution)?;
        let gs = crate::ai_service::tools::game_status_handle(&context.require_app()?).await;
        let gs = gs.lock().await;
        let mut present: Vec<i32> = gs.present_role_ids.iter().copied().collect();
        present.sort_unstable();
        Ok(json!({
            "ok": true,
            "mode": match gs.script_status.as_ref() {
                Some(script) => format!("剧本《{}》", script.name),
                None => "自由对话".to_string(),
            },
            "background": gs.background,
            "present_pic": gs.present_pic,
            "background_music": gs.background_music,
            "background_effect": gs.background_effect,
            "weather_effect": gs.weather_effect,
            "current_scene_id": gs.current_scene_id,
            "current_role_id": gs.current_role_id,
            "onstage_role_ids": gs.onstage_role_ids,
            "present_role_ids": present,
        }))
    }
}

/// 不注册占位工具——不可用的类型在这里标 available=false，模型一开始就知道别调。
pub struct DirectorListEvents;

pub struct DirectorListAssets;

#[async_trait]
impl Tool for DirectorListAssets {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "director_list_assets",
            "查询自由对话可用的背景、插图、音乐、音效和环境音文件名。只使用目录中实际存在的素材。",
            json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false}),
        )
    }

    async fn execute(
        &self,
        _context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        crate::ai_service::tools::ensure_no_args(&arguments, "director_list_assets")
            .map_err(ToolError::InvalidArguments)?;
        let mut assets = crate::api::script_editor::editor_list_global_assets()
            .await
            .map_err(ToolError::Execution)?;
        // 自由对话的音效与音乐共用引擎的全局 musics 目录。
        assets.sound = assets.music.clone();
        Ok(json!({ "ok": true, "assets": assets }))
    }
}

#[async_trait]
impl Tool for DirectorListEvents {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "director_list_events",
            "列出导演能执行的事件类型、各自参数与可选值。动手前先看一遍，避免凭空编参数。\
             清单里 available=false 的类型暂不支持，不要调用。",
            json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false}),
        )
    }

    async fn execute(
        &self,
        _context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        crate::ai_service::tools::ensure_no_args(&arguments, "director_list_events")
            .map_err(ToolError::Execution)?;
        let events: Vec<Value> = build_schema()
            .events
            .iter()
            .map(|event| {
                let available = DIRECTOR_EVENT_TOOLS.contains(&event.type_key);
                json!({
                    "type": event.type_key,
                    "label": event.label,
                    "available": available,
                    "fields": if available { fields_of(event) } else { Vec::new() },
                    "reason": (!available).then_some("依赖剧本运行时状态，自由对话里没有容器"),
                })
            })
            .collect();
        Ok(json!({ "ok": true, "events": events, "effects": KNOWN_EFFECTS }))
    }
}

fn fields_of(event: &EventSpec) -> Vec<Value> {
    event
        .fields
        .iter()
        .map(|field| {
            json!({
                "key": field.key,
                "label": field.label,
                "required": field.required,
                "options": field.options,
                "asset_kind": field.asset_kind,
                "hint": field.hint,
            })
        })
        .collect()
}

pub fn director_registry() -> ToolRegistry {
    let registry = ToolRegistry::new();
    registry
        .register(Arc::new(DirectorListAssets))
        .expect("注册 director_list_assets 失败");
    registry
        .register(Arc::new(DirectorSceneLookup))
        .expect("注册 director_scene_lookup 失败");
    registry
        .register(Arc::new(DirectorListEvents))
        .expect("注册 director_list_events 失败");
    for name in DIRECTOR_EVENT_TOOLS {
        registry
            .register(Arc::new(EventTool::new(name)))
            .expect("注册导演事件工具失败");
    }
    registry
}
