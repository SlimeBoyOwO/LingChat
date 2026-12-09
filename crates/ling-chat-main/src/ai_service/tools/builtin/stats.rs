//! 数值工具：角色查看与修改玩家配置的各项数值（好感、金钱、体力……）。
//!
//! 定义表由用户在设置页配置，范围与初值都在定义里；这里只读写每存档的当前值。

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::ai_service::game_system::stat_store::{StatDefinition, StatStore};
use crate::ai_service::game_system::status_ops::stats;
use crate::ai_service::tools::executor::{Tool, ToolContext, ToolError, ToolResult};
use crate::ai_service::tools::{ensure_no_args, game_status_handle};
use crate::ai_service::types::ToolDefinition;

const STAT_LIST_PROMPT: &str = "查看全部数值（键、名称、说明、范围与当前值）";

const STAT_SET_PROMPT: &str = "把某个数值直接设为指定值：状态被剧情整体改写时用。超出范围会被夹到边界；不确定当前值时先用 stat_list 确认";

const STAT_ADD_PROMPT: &str = "给某个数值加减：好感 +5、金钱 -30 这类相对变化。delta 为负数表示减少；超出范围会被夹到边界";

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

fn parse_key(obj: &Map<String, Value>, tool: &str) -> Result<String, ToolError> {
    obj.get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ToolError::InvalidArguments(format!("{tool} 需要非空的 key")))
}

/// 解析数值；模型偶尔把数字写成字符串。
fn parse_number(obj: &Map<String, Value>, field: &str) -> Result<f64, ToolError> {
    let value = obj
        .get(field)
        .filter(|value| !value.is_null())
        .ok_or_else(|| ToolError::InvalidArguments(format!("缺少 {field}")))?;
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .filter(|number| number.is_finite())
    .ok_or_else(|| ToolError::InvalidArguments(format!("{field} 必须是数字")))
}

fn load_definitions() -> Result<Vec<StatDefinition>, ToolError> {
    StatStore::new(&crate::api::data_dir())
        .load_all()
        .map_err(exec_err)
}

/// 落一次存档快照并广播变更后的数值。
async fn commit(
    app: &AppHandle,
    definitions: &[StatDefinition],
) -> Result<Vec<stats::StatEntry>, ToolError> {
    let db = app.state::<AppState>().db.clone();
    let gs = game_status_handle(app).await;
    let entries = {
        let gs = gs.lock().await;
        gs.persist_stats_if_bound(&db).await;
        stats::entries(&gs.global_variables, definitions)
    };
    if let Err(e) = app.emit(stats::STATS_CHANGED_EVENT, &entries) {
        tracing::warn!("广播数值变更事件失败: {e}");
    }
    Ok(entries)
}

/// stat_list：查看全部数值。
pub struct StatList;

#[async_trait]
impl Tool for StatList {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "stat_list",
            STAT_LIST_PROMPT,
            json!({
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": false
            }),
        )
        .with_rag_examples(["现在数值是多少", "看看好感度", "我还有多少钱"])
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        ensure_no_args(&arguments, "stat_list").map_err(ToolError::Execution)?;
        let app = context.require_app()?;
        let definitions = load_definitions()?;
        let gs = game_status_handle(&app).await;
        let entries = stats::entries(&gs.lock().await.global_variables, &definitions);
        Ok(json!({ "ok": true, "total": entries.len(), "stats": entries }))
    }
}

/// stat_set：把某个数值设为指定值。
pub struct StatSet;

#[async_trait]
impl Tool for StatSet {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "stat_set",
            STAT_SET_PROMPT,
            json!({
                "type": "object",
                "properties": {
                    "key": {"type": "string", "description": "数值的键或名称"},
                    "value": {"type": "number", "description": "要设成的新值"}
                },
                "required": ["key", "value"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples(["把好感度设成 80", "金钱改成 100"])
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let obj = require_object(&arguments, "stat_set")?;
        let key = parse_key(obj, "stat_set")?;
        let value = parse_number(obj, "value")?;
        let app = context.require_app()?;
        let definitions = load_definitions()?;
        let (before, entry) = {
            let gs = game_status_handle(&app).await;
            let mut gs = gs.lock().await;
            let before = stats::find_definition(&definitions, &key)
                .map(|definition| stats::value_of(&gs.global_variables, definition));
            let entry =
                stats::set(&mut gs.global_variables, &definitions, &key, value).map_err(exec_err)?;
            (before, entry)
        };
        commit(&app, &definitions).await?;
        Ok(json!({ "ok": true, "before": before, "stat": entry }))
    }
}

/// stat_add：给某个数值加减。
pub struct StatAdd;

#[async_trait]
impl Tool for StatAdd {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition::new(
            "stat_add",
            STAT_ADD_PROMPT,
            json!({
                "type": "object",
                "properties": {
                    "key": {"type": "string", "description": "数值的键或名称"},
                    "delta": {"type": "number", "description": "变化量，负数表示减少"}
                },
                "required": ["key", "delta"],
                "additionalProperties": false
            }),
        )
        .with_rag_examples(["好感度加 5", "钱少了 30", "体力恢复 20"])
    }

    fn lenient_arguments(&self) -> bool {
        true
    }

    async fn execute(
        &self,
        context: &ToolContext,
        arguments: Value,
    ) -> Result<ToolResult, ToolError> {
        let obj = require_object(&arguments, "stat_add")?;
        let key = parse_key(obj, "stat_add")?;
        let delta = parse_number(obj, "delta")?;
        let app = context.require_app()?;
        let definitions = load_definitions()?;
        let (before, entry) = {
            let gs = game_status_handle(&app).await;
            let mut gs = gs.lock().await;
            let before = stats::find_definition(&definitions, &key)
                .map(|definition| stats::value_of(&gs.global_variables, definition));
            let entry =
                stats::add(&mut gs.global_variables, &definitions, &key, delta).map_err(exec_err)?;
            (before, entry)
        };
        commit(&app, &definitions).await?;
        Ok(json!({ "ok": true, "before": before, "stat": entry }))
    }
}
