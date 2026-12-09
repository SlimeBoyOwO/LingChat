//! 发放物品事件 —— 剧本流程中往玩家背包里放东西。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde_json::Value;
use tauri::Emitter;

use crate::ai_service::game_system::script_engine::events::{
    ScriptContext, ScriptEvent, register_event,
};
use crate::ai_service::game_system::status_ops::inventory;

pub struct GiveItemEvent {
    name: String,
    description: String,
    count: i64,
}

impl GiveItemEvent {
    fn from_event_data(data: &Value) -> Self {
        Self {
            name: data
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            description: data
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            count: data.get("count").and_then(|v| v.as_i64()).unwrap_or(1),
        }
    }
}

#[async_trait]
impl ScriptEvent for GiveItemEvent {
    async fn execute(&mut self, ctx: &mut ScriptContext<'_>) -> Result<Option<String>> {
        let count = i32::try_from(self.count).unwrap_or(i32::MAX);
        let items = {
            let mut gs = ctx.game_status.lock().await;
            inventory::grant(&mut gs.global_variables, &self.name, &self.description, count)
                .map_err(|e| anyhow!("{e}"))?;
            gs.persist_inventory_if_bound(ctx.db).await;
            inventory::items(&gs.global_variables)
        };
        if let Err(e) = ctx.app.emit(inventory::INVENTORY_CHANGED_EVENT, &items) {
            tracing::warn!("广播背包变更事件失败: {e}");
        }
        Ok(None)
    }

    fn event_type() -> &'static str {
        "give_item"
    }
}

pub fn register() {
    register_event(GiveItemEvent::event_type(), |data| {
        Box::new(GiveItemEvent::from_event_data(&data))
    });
}
