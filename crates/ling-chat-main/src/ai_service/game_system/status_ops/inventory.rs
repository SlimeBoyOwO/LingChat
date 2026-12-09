//! 背包的状态操作：物品 + 数量，存在存档全局变量里，随存档一起隔离与另存。
//!
//! 不另起数据库表：背包跟着会话走，绑档后随存档快照落盘，另存到别的档时自然带走，
//! 删档也没有残留要清。

use std::collections::HashMap;

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::db::managers::save_repo::SaveRepo;

/// 背包在存档全局变量里的键。
pub const INVENTORY_VAR_KEY: &str = "inventory.items";

/// 前端监听的背包变更事件，载荷是变更后的完整物品列表。
pub const INVENTORY_CHANGED_EVENT: &str = "inventory:changed";

/// 单件物品的数量上限，发放时超出部分截断。
const MAX_COUNT: i32 = 999;

/// 背包里的一件物品。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InventoryItem {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub count: i32,
}

/// 读出背包（按获得顺序）。
pub fn items(vars: &HashMap<String, Value>) -> Vec<InventoryItem> {
    vars.get(INVENTORY_VAR_KEY)
        .and_then(|value| serde_json::from_value::<Vec<InventoryItem>>(value.clone()).ok())
        .unwrap_or_default()
}

fn write(vars: &mut HashMap<String, Value>, list: Vec<InventoryItem>) {
    if list.is_empty() {
        vars.remove(INVENTORY_VAR_KEY);
        return;
    }
    if let Ok(value) = serde_json::to_value(list) {
        vars.insert(INVENTORY_VAR_KEY.to_string(), value);
    }
}

/// 发放物品：同名合并数量，描述留空时保留已有描述。返回合并后的那一项。
pub fn grant(
    vars: &mut HashMap<String, Value>,
    name: &str,
    description: &str,
    count: i32,
) -> Result<InventoryItem, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("物品名称不能为空".to_string());
    }
    if count <= 0 {
        return Err("发放数量必须大于 0".to_string());
    }
    let count = count.min(MAX_COUNT);
    let description = description.trim();
    let mut list = items(vars);
    let item = match list.iter_mut().find(|item| item.name == name) {
        Some(existing) => {
            existing.count = (existing.count + count).min(MAX_COUNT);
            if !description.is_empty() {
                existing.description = description.to_string();
            }
            existing.clone()
        },
        None => {
            let item = InventoryItem {
                name: name.to_string(),
                description: description.to_string(),
                count,
            };
            list.push(item.clone());
            item
        },
    };
    write(vars, list);
    Ok(item)
}

/// 消耗 / 收回物品：数量不够报错，扣到 0 时整项移除。返回剩余数量（0 = 已用完）。
pub fn take(vars: &mut HashMap<String, Value>, name: &str, count: i32) -> Result<i32, String> {
    let name = name.trim();
    if count <= 0 {
        return Err("数量必须大于 0".to_string());
    }
    let mut list = items(vars);
    let index = list
        .iter()
        .position(|item| item.name == name)
        .ok_or_else(|| format!("背包里没有「{name}」"))?;
    if list[index].count < count {
        return Err(format!(
            "「{name}」只有 {} 个，不够 {count} 个",
            list[index].count
        ));
    }
    list[index].count -= count;
    let left = list[index].count;
    if left == 0 {
        list.remove(index);
    }
    write(vars, list);
    Ok(left)
}

/// 注入本轮上下文的背包状态块；背包为空时不注入。
pub fn prompt_block(vars: &HashMap<String, Value>) -> Option<String> {
    let list = items(vars);
    if list.is_empty() {
        return None;
    }
    let detail = list
        .iter()
        .map(|item| {
            if item.description.is_empty() {
                format!("{}×{}", item.name, item.count)
            } else {
                format!("{}×{}（{}）", item.name, item.count, item.description)
            }
        })
        .collect::<Vec<_>>()
        .join("、");
    Some(format!(
        "玩家背包里有：{detail}。这些物品可以由玩家使用；如需发放或收回，请使用背包工具。"
    ))
}

impl GameStatus {
    /// 背包变动后落一次存档快照（未绑档时跳过，失败只告警）。
    pub async fn persist_inventory_if_bound(&self, db: &DatabaseConnection) {
        let Some(save_id) = self.active_save_id else {
            return;
        };
        match serde_json::to_string(&self.to_snapshot()) {
            Ok(snapshot) => {
                if let Err(e) = SaveRepo::update_save_status(db, save_id, &snapshot).await {
                    tracing::warn!("背包变动后落档失败: {e}");
                }
            },
            Err(e) => tracing::warn!("序列化状态失败: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grant_merges_same_name_and_take_removes_when_empty() {
        let mut vars = HashMap::new();
        grant(&mut vars, "苹果", "脆甜的红苹果", 2).unwrap();
        grant(&mut vars, "苹果", "", 1).unwrap();
        grant(&mut vars, "钥匙", "", 1).unwrap();
        let list = items(&vars);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].count, 3);
        assert_eq!(list[0].description, "脆甜的红苹果");

        assert_eq!(take(&mut vars, "苹果", 3).unwrap(), 0);
        assert!(take(&mut vars, "苹果", 1).is_err());
        assert_eq!(items(&vars).len(), 1);
    }

    #[test]
    fn prompt_block_skips_empty_inventory() {
        let mut vars = HashMap::new();
        assert!(prompt_block(&vars).is_none());
        grant(&mut vars, "旧车票", "", 1).unwrap();
        assert!(prompt_block(&vars).unwrap().contains("旧车票×1"));
    }
}
