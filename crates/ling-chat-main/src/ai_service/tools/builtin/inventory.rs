//! 背包工具：角色查看、发放与收回玩家背包里的物品。

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::ai_service::game_system::status_ops::inventory;
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::{ensure_no_args, game_status_handle};
use crate::ai_service::types::ToolDefinition;

const INVENTORY_LIST_PROMPT: &str = "查看玩家背包里的全部物品（名称、描述、数量）";

const INVENTORY_GRANT_PROMPT: &str = "往玩家背包里发放物品：剧情里对方得到了、捡到了、买到了，\
或者你亲手送了东西给对方。同名物品会合并数量；description 用一句话说明它是什么、有什么用";

const INVENTORY_REMOVE_PROMPT: &str = "从玩家背包里收回或消耗物品：对方把东西交给了你、用掉了、\
丢掉了或被拿走了。数量不够会报错，可以先用 inventory_list 确认";

fn exec_err(e: impl std::fmt::Display) -> ToolError {
    ToolError::Execution(e.to_string())
}

fn require_object<'a>(
    arguments: &'a Value,
    tool: &str,
) -> Result<&'a Map<String, Value>, ToolError> {
    arguments
        .as_object()
        .ok_or_else(|| ToolError::InvalidArguments(format!("{tool} 参数必须是 JSON object")))
}

fn parse_name(obj: &Map<String, Value>, tool: &str) -> Result<String, ToolError> {
    obj.get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ToolError::InvalidArguments(format!("{tool} 需要非空的 name")))
}

/// 解析数量；模型偶尔把数字写成字符串或浮点。缺省时用 default。
fn parse_count(obj: &Map<String, Value>, default: i32) -> Result<i32, ToolError> {
    let Some(value) = obj.get("count").filter(|value| !value.is_null()) else {
        return Ok(default);
    };
    let count = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .ok_or_else(|| ToolError::InvalidArguments("count 必须是整数".to_string()))?;
    if count.fract() != 0.0 || !(1.0..=999.0).contains(&count) {
        return Err(ToolError::InvalidArguments(
            "count 必须是 1~999 的整数".to_string(),
        ));
    }
    Ok(count as i32)
}

/// 落一次存档快照并广播变更后的背包。
async fn commit(app: &AppHandle) -> Result<Vec<inventory::InventoryItem>, ToolError> {
    let db = app.state::<AppState>().db.clone();
    let gs = game_status_handle(app).await;
    let items = {
        let gs = gs.lock().await;
        gs.persist_inventory_if_bound(&db).await;
        inventory::items(&gs.global_variables)
    };
    if let Err(e) = app.emit(inventory::INVENTORY_CHANGED_EVENT, &items) {
        tracing::warn!("广播背包变更事件失败: {e}");
    }
    Ok(items)
}

/// inventory_list：查看玩家背包。
pub struct InventoryList;

#[async_trait]
impl Tool for InventoryList {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "inventory_list",
            INVENTORY_LIST_PROMPT,
            json!({
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": false
            }),
        )
        .with_rag_examples(["我背包里有什么", "看看我身上带了什么", "我还有几个苹果"])
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        ensure_no_args(&arguments, "inventory_list").map_err(ToolError::Execution)?;
        let app = context.require_app()?;
        let gs = game_status_handle(&app).await;
        let items = inventory::items(&gs.lock().await.global_variables);
        Ok(json!({ "ok": true, "total": items.len(), "items": items }))
    }
}

/// inventory_grant：往玩家背包里发放物品。
pub struct InventoryGrant;

#[async_trait]
impl Tool for InventoryGrant {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "inventory_grant",
            INVENTORY_GRANT_PROMPT,
            json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "物品名称"},
                    "description": {"type": "string", "description": "一句话说明它是什么、有什么用"},
                    "count": {"type": "integer", "description": "数量，缺省 1"}
                },
                "required": ["name"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples(["这个给你", "送你一朵花", "你捡到了什么", "把东西收好"])
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let obj = require_object(&arguments, "inventory_grant")?;
        let name = parse_name(obj, "inventory_grant")?;
        let description = obj
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let count = parse_count(obj, 1)?;
        let app = context.require_app()?;
        let item = {
            let gs = game_status_handle(&app).await;
            let mut gs = gs.lock().await;
            inventory::grant(&mut gs.global_variables, &name, description, count)
                .map_err(exec_err)?
        };
        let items = commit(&app).await?;
        Ok(json!({ "ok": true, "item": item, "total": items.len() }))
    }
}

/// inventory_remove：从玩家背包里收回或消耗物品。
pub struct InventoryRemove;

#[async_trait]
impl Tool for InventoryRemove {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "inventory_remove",
            INVENTORY_REMOVE_PROMPT,
            json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "物品名称"},
                    "count": {"type": "integer", "description": "数量，缺省 1"}
                },
                "required": ["name"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples(["把苹果还给我", "东西被你拿走了", "用掉了一个"])
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let obj = require_object(&arguments, "inventory_remove")?;
        let name = parse_name(obj, "inventory_remove")?;
        let count = parse_count(obj, 1)?;
        let app = context.require_app()?;
        let left = {
            let gs = game_status_handle(&app).await;
            let mut gs = gs.lock().await;
            inventory::take(&mut gs.global_variables, &name, count).map_err(exec_err)?
        };
        let items = commit(&app).await?;
        Ok(json!({ "ok": true, "name": name, "left": left, "total": items.len() }))
    }
}
