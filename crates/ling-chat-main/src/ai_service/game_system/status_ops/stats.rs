//! 数值的状态操作：定义表给出范围与初值，每存档的当前值存在存档全局变量里。
//!
//! 与背包一样不另起数据库表：数值跟着会话走，绑档后随存档快照落盘，另存到别的档时
//! 自然带走，删档也没有残留要清。

use std::collections::HashMap;

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::stat_store::StatDefinition;
use crate::db::managers::save_repo::SaveRepo;

/// 数值在存档全局变量里的键。
pub const STATS_VAR_KEY: &str = "stats.values";

/// 前端监听的数值变更事件，载荷是变更后的完整数值列表。
pub const STATS_CHANGED_EVENT: &str = "stats:changed";

/// 一条数值：定义 + 当前值，给前端与工具用。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatEntry {
    pub key: String,
    pub name: String,
    pub description: String,
    pub unit: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: f64,
    pub value: f64,
}

impl StatEntry {
    fn new(definition: &StatDefinition, value: f64) -> Self {
        Self {
            key: definition.key.clone(),
            name: definition.name.clone(),
            description: definition.description.clone(),
            unit: definition.unit.clone(),
            min: definition.min,
            max: definition.max,
            default: definition.default,
            value,
        }
    }
}

/// 按键找定义：先精确匹配，再忽略大小写，最后按展示名匹配（模型常把名称当键传）。
pub fn find_definition<'a>(
    definitions: &'a [StatDefinition],
    key: &str,
) -> Option<&'a StatDefinition> {
    let key = key.trim();
    definitions
        .iter()
        .find(|definition| definition.key == key)
        .or_else(|| {
            definitions
                .iter()
                .find(|definition| definition.key.eq_ignore_ascii_case(key))
        })
        .or_else(|| definitions.iter().find(|definition| definition.name == key))
}

/// 读出存档里显式记录的值；没记录过的键不在其中。
pub fn values(vars: &HashMap<String, Value>) -> HashMap<String, f64> {
    vars.get(STATS_VAR_KEY)
        .and_then(|value| serde_json::from_value::<HashMap<String, f64>>(value.clone()).ok())
        .unwrap_or_default()
}

fn write(vars: &mut HashMap<String, Value>, stored: HashMap<String, f64>) {
    if stored.is_empty() {
        vars.remove(STATS_VAR_KEY);
        return;
    }
    if let Ok(value) = serde_json::to_value(stored) {
        vars.insert(STATS_VAR_KEY.to_string(), value);
    }
}

/// 当前值：存档里有就用存档的，否则用定义初值；都夹进定义范围。
pub fn value_of(vars: &HashMap<String, Value>, definition: &StatDefinition) -> f64 {
    definition.clamp(values(vars).get(&definition.key).copied().unwrap_or(definition.default))
}

/// 全部数值（定义 + 当前值），顺序与定义表一致。
pub fn entries(vars: &HashMap<String, Value>, definitions: &[StatDefinition]) -> Vec<StatEntry> {
    definitions
        .iter()
        .map(|definition| StatEntry::new(definition, value_of(vars, definition)))
        .collect()
}

fn missing_key(definitions: &[StatDefinition], key: &str) -> String {
    if definitions.is_empty() {
        return "还没有配置任何数值，请先在设置里添加".to_string();
    }
    let keys = definitions
        .iter()
        .map(|definition| definition.key.as_str())
        .collect::<Vec<_>>()
        .join("、");
    format!("没有名为「{key}」的数值，可用的键：{keys}")
}

/// 设值：夹进定义范围，返回夹完的那条数值。等于初值时把记录删掉，保持存档干净。
pub fn set(
    vars: &mut HashMap<String, Value>,
    definitions: &[StatDefinition],
    key: &str,
    value: f64,
) -> Result<StatEntry, String> {
    if !value.is_finite() {
        return Err("数值必须是有效数字".to_string());
    }
    let definition =
        find_definition(definitions, key).ok_or_else(|| missing_key(definitions, key))?;
    let clamped = definition.clamp(value);
    let mut stored = values(vars);
    if clamped == definition.default {
        stored.remove(&definition.key);
    } else {
        stored.insert(definition.key.clone(), clamped);
    }
    write(vars, stored);
    Ok(StatEntry::new(definition, clamped))
}

/// 增减：在当前值上加减，返回夹完的那条数值。
pub fn add(
    vars: &mut HashMap<String, Value>,
    definitions: &[StatDefinition],
    key: &str,
    delta: f64,
) -> Result<StatEntry, String> {
    if !delta.is_finite() {
        return Err("变化量必须是有效数字".to_string());
    }
    let definition =
        find_definition(definitions, key).ok_or_else(|| missing_key(definitions, key))?;
    let current = value_of(vars, definition);
    set(vars, definitions, &definition.key, current + delta)
}

/// 清掉定义表里已不存在的数值的残留值；返回是否有改动。
pub fn retain_known(vars: &mut HashMap<String, Value>, definitions: &[StatDefinition]) -> bool {
    let mut stored = values(vars);
    let before = stored.len();
    stored.retain(|key, _| definitions.iter().any(|definition| &definition.key == key));
    if stored.len() == before {
        return false;
    }
    write(vars, stored);
    true
}

/// 数字的展示文本：整数不带小数，小数最多两位且去掉多余的 0。
fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{}", value as i64);
    }
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// 注入本轮上下文的数值状态块；没有定义时不注入。
pub fn prompt_block(
    vars: &HashMap<String, Value>,
    definitions: &[StatDefinition],
) -> Option<String> {
    if definitions.is_empty() {
        return None;
    }
    let detail = entries(vars, definitions)
        .iter()
        .map(|entry| {
            let mut text = format!("{} {}", entry.name, format_number(entry.value));
            if !entry.unit.is_empty() {
                text.push_str(&entry.unit);
            }
            let mut notes = Vec::new();
            if !entry.description.is_empty() {
                notes.push(entry.description.clone());
            }
            match (entry.min, entry.max) {
                (Some(min), Some(max)) => notes.push(format!(
                    "范围 {}~{}",
                    format_number(min),
                    format_number(max)
                )),
                (Some(min), None) => notes.push(format!("不低于 {}", format_number(min))),
                (None, Some(max)) => notes.push(format!("不高于 {}", format_number(max))),
                (None, None) => {},
            }
            if !notes.is_empty() {
                text.push_str(&format!("（{}）", notes.join("；")));
            }
            text
        })
        .collect::<Vec<_>>()
        .join("、");
    Some(format!("当前数值：{detail}。数值变化请用数值工具修改，不要只在台词里口头描述。"))
}

impl GameStatus {
    /// 数值变动后落一次存档快照（未绑档时跳过，失败只告警）。
    pub async fn persist_stats_if_bound(&self, db: &DatabaseConnection) {
        let Some(save_id) = self.active_save_id else {
            return;
        };
        match serde_json::to_string(&self.to_snapshot()) {
            Ok(snapshot) => {
                if let Err(e) = SaveRepo::update_save_status(db, save_id, &snapshot).await {
                    tracing::warn!("数值变动后落档失败: {e}");
                }
            },
            Err(e) => tracing::warn!("序列化状态失败: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definitions() -> Vec<StatDefinition> {
        vec![
            StatDefinition {
                key: "affection".to_string(),
                name: "好感度".to_string(),
                description: String::new(),
                unit: String::new(),
                min: Some(0.0),
                max: Some(100.0),
                default: 50.0,
            },
            StatDefinition {
                key: "gold".to_string(),
                name: "金币".to_string(),
                description: "身上带的钱".to_string(),
                unit: "元".to_string(),
                min: Some(0.0),
                max: None,
                default: 0.0,
            },
        ]
    }

    #[test]
    fn set_clamps_and_add_accumulates() {
        let definitions = definitions();
        let mut vars = HashMap::new();

        let entry = set(&mut vars, &definitions, "好感度", 80.0).unwrap();
        assert_eq!(entry.value, 80.0);
        assert_eq!(entry.key, "affection");

        let entry = add(&mut vars, &definitions, "affection", 50.0).unwrap();
        assert_eq!(entry.value, 100.0, "超出上限应夹到 100");

        let entry = add(&mut vars, &definitions, "金币", -10.0).unwrap();
        assert_eq!(entry.value, 0.0, "低于下限应夹到 0");

        assert!(set(&mut vars, &definitions, "mood", 1.0).is_err());
    }

    #[test]
    fn default_value_is_not_stored() {
        let definitions = definitions();
        let mut vars = HashMap::new();
        set(&mut vars, &definitions, "affection", 70.0).unwrap();
        assert_eq!(values(&vars).len(), 1);
        set(&mut vars, &definitions, "affection", 50.0).unwrap();
        assert!(values(&vars).is_empty(), "回到初值后不该留记录");
        assert_eq!(value_of(&vars, &definitions[0]), 50.0);
    }

    #[test]
    fn prompt_block_lists_values_and_range() {
        let definitions = definitions();
        let mut vars = HashMap::new();
        assert!(prompt_block(&vars, &[]).is_none());
        let text = prompt_block(&vars, &definitions).unwrap();
        assert!(text.contains("好感度 50（范围 0~100）"));
        assert!(text.contains("金币 0元（身上带的钱；不低于 0）"));

        set(&mut vars, &definitions, "affection", 62.0).unwrap();
        assert!(prompt_block(&vars, &definitions).unwrap().contains("好感度 62"));
    }

    #[test]
    fn retain_known_drops_removed_definitions() {
        let definitions = definitions();
        let mut vars = HashMap::new();
        set(&mut vars, &definitions, "affection", 70.0).unwrap();
        set(&mut vars, &definitions, "gold", 30.0).unwrap();
        assert!(retain_known(&mut vars, &definitions[..1]));
        assert!(values(&vars).contains_key("affection"));
        assert!(!values(&vars).contains_key("gold"));
        assert!(!retain_known(&mut vars, &definitions[..1]));
    }
}
