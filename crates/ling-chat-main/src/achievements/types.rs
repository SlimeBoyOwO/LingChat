use serde::{Deserialize, Serialize};

/// 成就定义（内置目录或动态注册）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AchievementDef {
    pub title: String,
    pub description: String,
    /// "progress" | "achievement" | "challenge" | "adventure"
    #[serde(rename = "type")]
    pub ach_type: String,
    #[serde(default)]
    pub target_progress: u32,
    /// 隐藏成就：解锁前不展示真实标题/描述
    #[serde(default)]
    pub hidden: bool,
    /// 任务需求文案
    #[serde(default)]
    pub requirement: String,
    /// 内置图标键名，或带扩展名的图片/svg 路径
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// 图布局坐标 [列, 行]；页内无任何坐标时按图标列表展示
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<[i32; 2]>,
    /// 图布局中的前置节点，仅用于连线
    #[serde(default)]
    pub parents: Vec<String>,
    /// 奖励（预留）
    #[serde(default)]
    pub rewards: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub img_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
}

/// 成就状态（持久化到 achievement.json）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AchievementState {
    pub unlocked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocked_at: Option<String>,
    pub current_progress: u32,
}

/// 合并后的完整成就（返回给前端）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Achievement {
    pub id: String,
    pub title: String,
    pub description: String,
    #[serde(rename = "type")]
    pub ach_type: String,
    pub unlocked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocked_at: Option<String>,
    pub current_progress: u32,
    pub target_progress: u32,
    /// 隐藏成就：解锁前不展示真实标题/描述
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub requirement: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[i32; 2]>,
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub rewards: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub img_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u64>,
}

impl Achievement {
    /// 合并 AchievementDef + AchievementState → Achievement
    pub fn from_parts(id: String, def: &AchievementDef, state: &AchievementState) -> Self {
        Self {
            id,
            title: def.title.clone(),
            description: def.description.clone(),
            ach_type: def.ach_type.clone(),
            unlocked: state.unlocked,
            unlocked_at: state.unlocked_at.clone(),
            current_progress: state.current_progress,
            target_progress: def.target_progress,
            hidden: def.hidden,
            requirement: def.requirement.clone(),
            icon: def.icon.clone(),
            pos: def.pos,
            parents: def.parents.clone(),
            rewards: def.rewards.clone(),
            img_url: def.img_url.clone(),
            audio_url: def.audio_url.clone(),
            duration: def.duration,
        }
    }
}

/// 成就目录中的一个大分类（catalog.json）。
#[derive(Debug, Clone, Deserialize)]
pub struct CatalogCategory {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    pub pages: Vec<CatalogPage>,
}

/// 大分类下的一个小分类页。
#[derive(Debug, Clone, Deserialize)]
pub struct CatalogPage {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub achievements: Vec<CatalogEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    #[serde(flatten)]
    pub def: AchievementDef,
}

/// 返回给前端的分类树。
#[derive(Debug, Clone, Serialize)]
pub struct AchievementCategoryView {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub pages: Vec<AchievementPageView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AchievementPageView {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub achievements: Vec<Achievement>,
}
