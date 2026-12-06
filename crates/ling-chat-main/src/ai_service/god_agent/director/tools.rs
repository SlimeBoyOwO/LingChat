//! 导演只读查询与事件工具注册。

use crate::ai_service::game_system::script_engine::{
    events::known_effects::KNOWN_EFFECTS, schema::build_schema,
};
use crate::ai_service::god_agent::director::event_tools::{DIRECTOR_EVENT_TOOLS, EventTool};
use crate::ai_service::tools::{
    executor::{Tool, ToolContext, ToolError, ToolResult},
    registry::ToolRegistry,
};
use crate::ai_service::types::ToolDefinition;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;

enum Lookup {
    Scene,
    Assets,
    Events,
}

#[async_trait]
impl Tool for Lookup {
    fn definition(&self) -> ToolDefinition {
        let (name, description) = match self {
            Self::Scene => (
                "director_scene_lookup",
                "查询舞台此刻的模式、背景、音乐、氛围、天气、发言者与在场角色；素材是否存在请查 director_list_assets。",
            ),
            Self::Assets => (
                "director_list_assets",
                "查询自由对话可用的背景、插图、音乐、音效和环境音文件名，只使用实际存在的素材。",
            ),
            Self::Events => (
                "director_list_events",
                "列出导演事件的参数与可选值，动手前先查；available=false 的事件暂不支持，不要调用。",
            ),
        };
        ToolDefinition::new(
            name,
            description,
            json!({"type":"object", "properties":{}, "required":[], "additionalProperties":false}),
        )
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        crate::ai_service::tools::ensure_no_args(&arguments, &self.definition().function.name)
            .map_err(|error| {
                if matches!(self, Self::Assets) {
                    ToolError::InvalidArguments(error)
                } else {
                    ToolError::Execution(error)
                }
            })?;
        match self {
            Self::Scene => {
                let gs =
                    crate::ai_service::tools::game_status_handle(&context.require_app()?).await;
                let gs = gs.lock().await;
                let mut present: Vec<_> = gs.present_role_ids.iter().copied().collect();
                present.sort_unstable();
                Ok(json!({
                    "ok":true,
                    "mode":gs.script_status.as_ref().map_or_else(|| "自由对话".into(), |script| format!("剧本《{}》", script.name)),
                    "background":gs.background, "present_pic":gs.present_pic,
                    "background_music":gs.background_music, "background_effect":gs.background_effect,
                    "weather_effect":gs.weather_effect, "current_scene_id":gs.current_scene_id,
                    "current_role_id":gs.current_role_id, "onstage_role_ids":gs.onstage_role_ids, "present_role_ids":present,
                }))
            },
            Self::Assets => {
                let mut assets = crate::api::script_editor::editor_list_global_assets()
                    .await
                    .map_err(ToolError::Execution)?;
                assets.sound = assets.music.clone();
                Ok(json!({"ok":true, "assets":assets}))
            },
            Self::Events => {
                let events: Vec<_> = build_schema().events.iter().map(|event| {
                    let available = DIRECTOR_EVENT_TOOLS.contains(&event.type_key);
                    let fields: Vec<_> = event.fields.iter().filter(|_| available).map(|field| json!({
                        "key":field.key, "label":field.label, "required":field.required,
                        "options":field.options, "asset_kind":field.asset_kind, "hint":field.hint,
                    })).collect();
                    json!({
                        "type":event.type_key, "label":event.label, "available":available, "fields":fields,
                        "reason":(!available).then_some("依赖剧本运行时状态，自由对话里没有容器"),
                    })
                }).collect();
                Ok(json!({"ok":true, "events":events, "effects":KNOWN_EFFECTS}))
            },
        }
    }
}

pub fn director_registry() -> ToolRegistry {
    let registry = ToolRegistry::new();
    for query in [Lookup::Assets, Lookup::Scene, Lookup::Events] {
        registry
            .register(Arc::new(query))
            .expect("注册导演查询工具失败");
    }
    for name in DIRECTOR_EVENT_TOOLS {
        registry
            .register(Arc::new(EventTool::new(name)))
            .expect("注册导演事件工具失败");
    }
    registry
}
