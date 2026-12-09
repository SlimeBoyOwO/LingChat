//! 数值定义表：用户可配置的数值项，存 `<data_dir>/game_data/stats.json`。
//!
//! 定义表是全局的，所有存档共用一套；每存档的当前值在 `status_ops::stats` 里。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// 键的长度上限，防止把配置文件撑爆。
const MAX_KEY_LEN: usize = 64;

/// 一条数值定义：键、展示名、说明、单位、范围与初值。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatDefinition {
    /// 唯一键，AI 工具与存档都按它引用。
    pub key: String,
    /// 展示名。
    #[serde(default)]
    pub name: String,
    /// 一句话说明这个数值代表什么；可留空。
    #[serde(default)]
    pub description: String,
    /// 单位，如「点」「元」；可留空。
    #[serde(default)]
    pub unit: String,
    /// 下限；缺省不限制。
    #[serde(default)]
    pub min: Option<f64>,
    /// 上限；缺省不限制。
    #[serde(default)]
    pub max: Option<f64>,
    /// 新存档的初始值。
    #[serde(default)]
    pub default: f64,
}

impl StatDefinition {
    /// 把数值夹进定义允许的范围。
    pub fn clamp(&self, value: f64) -> f64 {
        let mut clamped = value;
        if let Some(min) = self.min {
            clamped = clamped.max(min);
        }
        if let Some(max) = self.max {
            clamped = clamped.min(max);
        }
        clamped
    }

    /// 校验定义本身；不合法时返回给用户看的原因。
    pub fn validate(&self) -> Result<(), String> {
        let key = self.key.trim();
        if key.is_empty() {
            return Err("键不能为空".to_string());
        }
        if key.chars().count() > MAX_KEY_LEN || key.chars().any(char::is_control) {
            return Err(format!("键「{key}」过长或含控制字符"));
        }
        if self.name.trim().is_empty() {
            return Err(format!("数值「{key}」缺少名称"));
        }
        if !self.default.is_finite() {
            return Err(format!("数值「{key}」的初值不是有效数字"));
        }
        if self.min.is_some_and(|min| !min.is_finite())
            || self.max.is_some_and(|max| !max.is_finite())
        {
            return Err(format!("数值「{key}」的范围不是有效数字"));
        }
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min > max
        {
            return Err(format!("数值「{key}」的下限大于上限"));
        }
        if self.clamp(self.default) != self.default {
            return Err(format!("数值「{key}」的初值超出范围"));
        }
        Ok(())
    }
}

/// 校验整张定义表：逐条校验，键不能重复。
pub fn validate_all(definitions: &[StatDefinition]) -> Result<(), String> {
    let mut seen = HashSet::new();
    for definition in definitions {
        definition.validate()?;
        if !seen.insert(definition.key.trim().to_string()) {
            return Err(format!("键「{}」重复", definition.key.trim()));
        }
    }
    Ok(())
}

/// JSON 文件存储，路径为 `<data_dir>/game_data/stats.json`
pub struct StatStore {
    path: PathBuf,
}

impl StatStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("game_data").join("stats.json"),
        }
    }

    fn ensure_dir(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(())
    }

    pub fn load_all(&self) -> Result<Vec<StatDefinition>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let content = std::fs::read_to_string(&self.path)
            .with_context(|| format!("读取数值定义失败: {:?}", self.path))?;
        let definitions: Vec<StatDefinition> = serde_json::from_str(&content)
            .with_context(|| format!("解析数值定义 JSON 失败: {:?}", self.path))?;
        Ok(definitions)
    }

    pub fn save_all(&self, definitions: &[StatDefinition]) -> Result<()> {
        self.ensure_dir()?;
        let content = serde_json::to_string_pretty(definitions)?;
        std::fs::write(&self.path, content)
            .with_context(|| format!("写入数值定义失败: {:?}", self.path))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> StatDefinition {
        StatDefinition {
            key: "affection".to_string(),
            name: "好感度".to_string(),
            description: String::new(),
            unit: String::new(),
            min: Some(0.0),
            max: Some(100.0),
            default: 50.0,
        }
    }

    #[test]
    fn clamp_keeps_value_inside_range() {
        let definition = definition();
        assert_eq!(definition.clamp(120.0), 100.0);
        assert_eq!(definition.clamp(-5.0), 0.0);
        assert_eq!(definition.clamp(60.0), 60.0);
    }

    #[test]
    fn validate_rejects_bad_definitions() {
        let mut definition = definition();
        assert!(definition.validate().is_ok());

        definition.min = Some(80.0);
        assert!(definition.validate().is_err(), "下限大于上限应报错");

        let mut definition = definition();
        definition.default = 500.0;
        assert!(definition.validate().is_err(), "初值超出范围应报错");

        let mut definition = definition();
        definition.key = " ".to_string();
        assert!(definition.validate().is_err(), "空键应报错");

        let mut definition = definition();
        definition.name = String::new();
        assert!(definition.validate().is_err(), "空名称应报错");
    }

    #[test]
    fn validate_all_rejects_duplicate_keys() {
        let definitions = vec![definition(), definition()];
        assert!(validate_all(&definitions).is_err());
        assert!(validate_all(&definitions[..1]).is_ok());
    }
}
