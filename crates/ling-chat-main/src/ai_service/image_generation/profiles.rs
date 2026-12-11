//! 生图供应商的命名配置与默认选择，和 LLM 供应商同存于 settings.json。

use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tauri::AppHandle;
use uuid::Uuid;

use super::{CodexPhotographySettings, ImageGenerationSettings, PhotographySettings};
use crate::ai_service::llm::provider_config::{load_role_assignment, save_role_assignment};
use crate::config::{self, keys};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ImageProfile {
    pub id: String,
    pub label: String,
    pub settings: ImageGenerationSettings,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ImageProfiles {
    pub profiles: Vec<ImageProfile>,
    /// 默认生图供应商，持久化在 LLM 角色 `image` 上。
    pub active_id: Option<String>,
    pub photography: PhotographySettings,
}

/// 从 settings.json 读取生图供应商列表、摄影配置与默认供应商角色。
pub fn load(app: &AppHandle) -> ImageProfiles {
    let Ok(store) = config::settings_store(app) else {
        return ImageProfiles::default();
    };
    let profiles = match store.get(keys::IMAGE_PROVIDERS) {
        Some(JsonValue::Array(items)) => items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
        _ => Vec::new(),
    };
    let photography = store
        .get(keys::IMAGE_PHOTOGRAPHY)
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let mut library = ImageProfiles {
        profiles,
        active_id: load_role_assignment(app).image_provider_id,
        photography,
    };
    library.normalize();
    library
}

/// 写回 settings.json；默认供应商与角色分配同步。
pub fn save(app: &AppHandle, library: &ImageProfiles) -> Result<()> {
    let store = config::settings_store(app)?;
    store.set(
        keys::IMAGE_PROVIDERS.to_string(),
        serde_json::to_value(&library.profiles)?,
    );
    store.set(
        keys::IMAGE_PHOTOGRAPHY.to_string(),
        serde_json::to_value(&library.photography)?,
    );
    store.save()?;
    let mut assignment = load_role_assignment(app);
    if assignment.image_provider_id != library.active_id {
        assignment.image_provider_id = library.active_id.clone();
        save_role_assignment(app, &assignment)?;
    }
    Ok(())
}

/// 读取后修改并写回，供命令层使用。
pub fn update(app: &AppHandle, change: ProfileChange) -> Result<ImageProfiles> {
    let mut library = load(app);
    library.change(change)?;
    save(app, &library)?;
    Ok(library)
}

impl ImageProfiles {
    pub fn active(&self) -> Option<&ImageProfile> {
        let id = self.active_id.as_ref()?;
        self.profiles.iter().find(|profile| &profile.id == id)
    }

    fn normalize(&mut self) {
        for profile in &mut self.profiles {
            profile.settings.normalize();
        }
        self.photography.normalize();
        if self.active().is_none() {
            self.active_id = self.profiles.first().map(|p| p.id.clone());
        }
    }

    pub fn settings_for(&self, expected_id: Option<&str>) -> Result<&ImageGenerationSettings> {
        let profile = self
            .active()
            .ok_or_else(|| anyhow!("请先在高级设置中添加生图供应商"))?;
        ensure!(
            expected_id.is_none_or(|id| id == profile.id),
            "默认生图供应商已更改，请确认后重新生成"
        );
        Ok(&profile.settings)
    }

    pub fn change(&mut self, change: ProfileChange) -> Result<()> {
        match change {
            ProfileChange::Save {
                id,
                label,
                mut settings,
            } => {
                settings.normalize();
                settings.validate()?;
                let label = label.trim().to_owned();
                ensure!(!label.is_empty(), "请输入供应商名称");
                if let Some(id) = id {
                    let profile = self
                        .profiles
                        .iter_mut()
                        .find(|p| p.id == id)
                        .ok_or_else(|| anyhow!("该供应商已删除，请刷新列表"))?;
                    profile.settings = settings;
                    profile.label = label;
                } else {
                    let id = Uuid::new_v4().to_string();
                    self.active_id.get_or_insert_with(|| id.clone());
                    self.profiles.push(ImageProfile {
                        id,
                        label,
                        settings,
                    });
                }
            },
            ProfileChange::Select { id } => {
                ensure!(
                    self.profiles.iter().any(|p| p.id == id),
                    "该供应商已删除，请刷新列表"
                );
                self.active_id = Some(id);
            },
            ProfileChange::Delete { id } => {
                self.profiles.retain(|p| p.id != id);
                if self.active_id.as_ref() == Some(&id) {
                    self.active_id = self.profiles.first().map(|p| p.id.clone());
                }
            },
            ProfileChange::Photography { mut settings } => {
                settings.codex = self.photography.codex.clone();
                settings.normalize();
                self.photography = settings;
            },
            ProfileChange::CodexPhotography { id, mut settings } => {
                let profile = self
                    .active()
                    .filter(|profile| profile.id == id && profile.settings.provider == "codex")
                    .ok_or_else(|| anyhow!("摄影供应商已更改，请重新打开拍摄设置"))?;
                settings.normalize();
                settings.validate(&profile.settings.model)?;
                self.photography.codex = settings;
            },
            ProfileChange::PhotoReferences {
                id,
                reference_type,
                reference_strength,
                reference_fidelity,
            } => {
                ensure!(
                    self.active_id.as_ref() == Some(&id),
                    "摄影供应商已更改，请重新打开拍摄设置"
                );
                let profile = self
                    .profiles
                    .iter_mut()
                    .find(|p| p.id == id && p.settings.provider == "novelai")
                    .ok_or_else(|| anyhow!("摄影供应商已更改，请重新打开拍摄设置"))?;
                let reference = &mut profile.settings.novelai;
                if let Some(value) = reference_type {
                    reference.reference_type = value;
                }
                if let Some(value) = reference_strength {
                    reference.reference_strength = value;
                }
                if let Some(value) = reference_fidelity {
                    reference.reference_fidelity = value;
                }
                reference.normalize();
                reference.validate()?;
            },
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ProfileChange {
    Save {
        id: Option<String>,
        label: String,
        settings: ImageGenerationSettings,
    },
    Select {
        id: String,
    },
    Delete {
        id: String,
    },
    Photography {
        settings: PhotographySettings,
    },
    CodexPhotography {
        id: String,
        settings: CodexPhotographySettings,
    },
    PhotoReferences {
        id: String,
        reference_type: Option<String>,
        reference_strength: Option<f64>,
        reference_fidelity: Option<f64>,
    },
}
