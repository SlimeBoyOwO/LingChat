//! 生图供应商的命名配置、默认选择与旧版单配置的读取。

use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use super::{ImageGenerationSettings, NovelAiSettings, PhotographySettings, list_providers};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ImageProfile {
    pub id: String,
    pub label: String,
    pub settings: ImageGenerationSettings,
}

#[derive(Clone, Debug, Serialize)]
pub struct ImageProfiles {
    pub profiles: Vec<ImageProfile>,
    pub active_id: Option<String>,
    pub photography: PhotographySettings,
}

#[derive(Deserialize, Serialize)]
pub struct LegacySettings {
    #[serde(flatten)]
    pub settings: ImageGenerationSettings,
    pub photography: Option<PhotographySettings>,
}

impl<'de> Deserialize<'de> for ImageProfiles {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Stored {
            profiles: Option<Vec<ImageProfile>>,
            active_id: Option<String>,
            #[serde(flatten)]
            legacy: LegacySettings,
        }
        let Some(stored) = Option::<Stored>::deserialize(deserializer)? else {
            return Ok(Self {
                profiles: Vec::new(),
                active_id: None,
                photography: Default::default(),
            });
        };
        Ok(match stored.profiles {
            Some(profiles) => Self {
                profiles,
                active_id: stored.active_id,
                photography: stored.legacy.photography.unwrap_or_default(),
            },
            None => Self::from_legacy(stored.legacy),
        })
    }
}

impl Default for ImageProfiles {
    fn default() -> Self {
        Self::from_legacy(LegacySettings {
            settings: Default::default(),
            photography: None,
        })
    }
}

impl ImageProfiles {
    fn from_legacy(legacy: LegacySettings) -> Self {
        let mut current = legacy.settings;
        current.normalize();
        let mut profiles = Vec::new();
        // 旧表单切换协议后仍保留另一套端点、令牌和 NovelAI 参数。
        if matches!(current.provider.as_str(), "codex" | "novelai")
            && (!current.base_url.is_empty() || !current.api_key.is_empty())
        {
            profiles.push(ImageProfile::imported(
                "legacy-openai",
                ImageGenerationSettings {
                    provider: "openai-compatible".into(),
                    base_url: std::mem::take(&mut current.base_url),
                    api_key: std::mem::take(&mut current.api_key),
                    timeout_secs: current.timeout_secs,
                    size: current.size.clone(),
                    quality: current.quality.clone(),
                    ..Default::default()
                },
            ));
        }
        if current.provider != "novelai" && current.novelai != NovelAiSettings::default() {
            profiles.push(ImageProfile::imported(
                "legacy-novelai",
                ImageGenerationSettings {
                    provider: "novelai".into(),
                    novelai: std::mem::take(&mut current.novelai),
                    timeout_secs: current.timeout_secs,
                    ..Default::default()
                },
            ));
        }
        profiles.insert(0, ImageProfile::imported("default", current));
        Self {
            profiles,
            active_id: Some("default".into()),
            photography: legacy.photography.unwrap_or_default(),
        }
    }

    pub fn active(&self) -> Option<&ImageProfile> {
        let id = self.active_id.as_ref()?;
        self.profiles.iter().find(|profile| &profile.id == id)
    }

    pub fn normalize(&mut self) {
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
                settings.normalize();
                self.photography = settings;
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

impl ImageProfile {
    fn imported(id: &str, settings: ImageGenerationSettings) -> Self {
        let label = list_providers()
            .into_iter()
            .find(|p| p.id == settings.provider)
            .map(|p| p.label.to_owned())
            .unwrap_or_else(|| settings.provider.clone());
        Self {
            id: id.into(),
            label,
            settings,
        }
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
    PhotoReferences {
        id: String,
        reference_type: Option<String>,
        reference_strength: Option<f64>,
        reference_fidelity: Option<f64>,
    },
}
