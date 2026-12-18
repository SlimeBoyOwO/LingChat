//! 应用程序设置（settings.json）读取辅助。

use serde_json::Value as JsonValue;
use tauri::AppHandle;

use crate::config;

/// 读取无符号整数：兼容保存为数字、字符串或布尔的值。
pub fn read_usize(app: &AppHandle, key: &str) -> Option<usize> {
    config::settings_store(app)
        .ok()
        .and_then(|store| store.get(key))
        .and_then(|value| match value {
            JsonValue::Number(n) => n.as_u64().map(|n| n as usize),
            JsonValue::String(s) => s.parse::<usize>().ok(),
            JsonValue::Bool(b) => Some(usize::from(u8::from(b))),
            _ => None,
        })
}

/// 读取布尔值：兼容旧版本保存的字符串 "true"/"false"。
pub fn read_bool(app: &AppHandle, key: &str) -> Option<bool> {
    config::settings_store(app)
        .ok()
        .and_then(|store| store.get(key))
        .and_then(|value| match value {
            JsonValue::Bool(b) => Some(b),
            JsonValue::String(s) => Some(s == "true"),
            _ => None,
        })
}
