//! 导演专用工具注册表。

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use tauri_plugin_store::StoreExt;

use crate::ai_service::game_system::script_engine::events::known_effects::KNOWN_EFFECTS;
use crate::ai_service::god_agent::director::event_tools::{DIRECTOR_EVENT_TOOLS, event_definition};
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::ToolDefinition;

/// 读取当前舞台状态。
pub struct DirectorSceneLookup;

#[async_trait]
impl Tool for DirectorSceneLookup {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "director_scene_lookup",
            "查看当前场景、环境和在场角色。",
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
        let app = context.require_app()?;
        let ambient_tracks: Vec<Value> = app
            .store(crate::config::STORE_FILE)
            .ok()
            .and_then(|store| store.get(crate::config::session::LAST_AMBIENT_TRACKS))
            .and_then(|value| serde_json::from_str(value.as_str()?).ok())
            .unwrap_or_default();
        let gs = crate::ai_service::tools::game_status_handle(&app).await;
        let gs = gs.lock().await;
        let present: Vec<Value> = gs.onstage_role_ids.iter().map(|id| {
            let role = gs.role_manager.get_loaded(*id);
            json!({"id":id,"name":role.map(|role| role.display_name.as_ref().unwrap_or(&role.settings.ai_name)),
                "clothes":role.map(|role| &role.current_clothes)})
        }).collect();
        Ok(json!({
            "ok": true,
            "mode": match gs.script_status.as_ref() {
                Some(script) => format!("剧本《{}》", script.name),
                None => "自由对话".to_string(),
            },
            "background": gs.background,
            "present_pic": gs.present_pic,
            "background_music": gs.background_music,
            "ambient_tracks": ambient_tracks,
            "background_effect": gs.background_effect,
            "weather_effect": gs.weather_effect,
            "current_scene_id": gs.current_scene_id,
            "current_role_id": gs.current_role_id,
            "onstage_role_ids": gs.onstage_role_ids,
            "characters": present,
        }))
    }
}

pub struct DirectorListEvents;

pub struct DirectorListAssets;

#[async_trait]
impl Tool for DirectorListAssets {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "director_list_assets",
            "查询可用角色、服装和媒体资源。",
            json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false}),
        )
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        crate::ai_service::tools::ensure_no_args(&arguments, "director_list_assets")
            .map_err(ToolError::InvalidArguments)?;
        let mut assets = crate::api::script_editor::editor_list_global_assets()
            .await
            .map_err(ToolError::Execution)?;
        // 自由对话的音效与音乐共用引擎的全局 musics 目录。
        assets.sound = assets.music.clone();
        let app = context.require_app()?;
        let state = tauri::Manager::state::<crate::AppState>(&app);
        let db = &state.db;
        let roles = crate::db::managers::role_repo::RoleRepo::get_all_main_roles(db)
            .await
            .map_err(|error| ToolError::Execution(error.to_string()))?;
        let characters: Vec<_> = roles.into_iter().filter_map(|role| {
            let folder = role.resource_folder?;
            let settings = crate::api::character::read_character_settings(&folder);
            let clothes: Vec<_> = crate::api::character::scan_clothes(&folder).into_iter().map(|item| item.title).collect();
            Some(json!({"id":role.id,"name":settings.ai_name,"title":role.name,"clothes":clothes}))
        }).collect();
        Ok(json!({ "ok": true, "assets": assets, "characters": characters }))
    }
}

#[async_trait]
impl Tool for DirectorListEvents {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "director_list_events",
            "查询事件参数和可用特效。",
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
        let events: Vec<_> = DIRECTOR_EVENT_TOOLS
            .iter()
            .map(|key| event_definition(key).function)
            .collect();
        Ok(json!({ "ok": true, "events": events, "effects": KNOWN_EFFECTS }))
    }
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
    registry
}
