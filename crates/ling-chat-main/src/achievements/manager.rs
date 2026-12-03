use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::achievements::types::{
    Achievement, AchievementCategoryView, AchievementDef, AchievementPageView, AchievementState,
    CatalogCategory,
};

// ========== 内置成就目录 ==========

#[derive(serde::Deserialize)]
struct Catalog {
    categories: Vec<CatalogCategory>,
}

/// 内置成就目录：分类 → 小分类页 → 成就，顺序即展示顺序。
static CATALOG: LazyLock<Vec<CatalogCategory>> = LazyLock::new(|| {
    serde_json::from_str::<Catalog>(include_str!("catalog.json"))
        .expect("内置成就目录 catalog.json 解析失败")
        .categories
});

/// 不在目录中的动态成就（剧本成就）归入的页
const DYNAMIC_PAGE_ID: &str = "script";

static DEFAULT_ACHIEVEMENTS: LazyLock<HashMap<&'static str, AchievementDef>> =
    LazyLock::new(|| {
        CATALOG
            .iter()
            .flat_map(|c| &c.pages)
            .flat_map(|p| &p.achievements)
            .map(|e| (e.id.as_str(), e.def.clone()))
            .collect()
    });

// ========== AchievementManager ==========

/// 内置成就的键名集合。剧本编辑器的校验器用它检查「解锁成就」事件是否与
/// 内置成就重名（重名会覆盖内置定义，应当禁止）。
pub fn builtin_achievement_ids() -> Vec<&'static str> {
    DEFAULT_ACHIEVEMENTS.keys().copied().collect()
}

pub struct AchievementManager {
    file_path: PathBuf,
    /// 动态注册的成就（如冒险脚本定义的 completion_achievements）
    dynamic_achievements: HashMap<String, AchievementDef>,
    /// 运行时状态（解锁、进度等）
    state: HashMap<String, AchievementState>,
    dirty: bool,
}

impl AchievementManager {
    pub fn new(data_dir: &Path) -> Self {
        let file_path = data_dir.join("game_data").join("achievement.json");
        let state = Self::load_from_file(&file_path);
        let mut manager = Self {
            file_path,
            dynamic_achievements: HashMap::new(),
            state,
            dirty: false,
        };
        // 确保所有默认成就都有状态条目
        manager.ensure_default_states();
        // 检查是否有新成就需要初始化
        let needs_save = DEFAULT_ACHIEVEMENTS
            .keys()
            .any(|id| !manager.state.contains_key(*id));
        if needs_save {
            manager.save();
        } else {
            manager.dirty = false;
        }
        manager
    }

    fn load_from_file(file_path: &Path) -> HashMap<String, AchievementState> {
        if !file_path.exists() {
            return HashMap::new();
        }
        std::fs::read_to_string(file_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn ensure_default_states(&mut self) {
        for id in DEFAULT_ACHIEVEMENTS.keys() {
            self.state
                .entry(id.to_string())
                .or_insert_with(|| AchievementState {
                    unlocked: false,
                    unlocked_at: None,
                    current_progress: 0,
                });
        }
    }

    // ========== 公共 API ==========

    /// 按目录顺序组装分类树；不在目录中的动态成就归入剧本成就页
    pub fn get_tree(&self) -> Vec<AchievementCategoryView> {
        let build = |id: &str, def: &AchievementDef| {
            let state = self.state.get(id).cloned().unwrap_or_default();
            let mut ach = Achievement::from_parts(id.to_string(), def, &state);
            Self::mask_hidden(&mut ach, def, &state);
            ach
        };

        let mut dynamic: Vec<Achievement> = self
            .dynamic_achievements
            .iter()
            .filter(|(id, _)| !DEFAULT_ACHIEVEMENTS.contains_key(id.as_str()))
            .map(|(id, def)| build(id, def))
            .collect();
        dynamic.sort_by(|a, b| a.id.cmp(&b.id));

        CATALOG
            .iter()
            .map(|category| AchievementCategoryView {
                id: category.id.clone(),
                name: category.name.clone(),
                icon: category.icon.clone(),
                pages: category
                    .pages
                    .iter()
                    .map(|page| {
                        let mut achievements: Vec<Achievement> = page
                            .achievements
                            .iter()
                            .map(|e| build(&e.id, &e.def))
                            .collect();
                        if page.id == DYNAMIC_PAGE_ID {
                            achievements.append(&mut dynamic);
                        }
                        AchievementPageView {
                            id: page.id.clone(),
                            name: page.name.clone(),
                            icon: page.icon.clone(),
                            achievements,
                        }
                    })
                    .collect(),
            })
            .collect()
    }

    /// 把指定成就恢复为未解锁、进度归零并落盘
    pub fn reset(&mut self, ids: &[String]) {
        for id in ids {
            if let Some(state) = self.state.get_mut(id) {
                *state = AchievementState::default();
            }
        }
        self.save();
    }

    /// 隐藏成就未解锁时，对其标题/描述/任务脱敏
    fn mask_hidden(ach: &mut Achievement, def: &AchievementDef, state: &AchievementState) {
        if def.hidden && !state.unlocked {
            ach.title = "???".to_string();
            ach.description = "达成特定条件后解锁".to_string();
            ach.requirement = "???".to_string();
        }
    }

    /// 注册动态成就（如冒险的 completion_achievements）
    pub fn register_achievement(&mut self, id: String, def: AchievementDef) {
        self.dynamic_achievements.insert(id.clone(), def);
        self.state.entry(id).or_insert(AchievementState {
            unlocked: false,
            unlocked_at: None,
            current_progress: 0,
        });
    }

    /// 增加成就进度，到达目标时自动解锁
    pub fn increment_progress(&mut self, id: &str, amount: u32) -> Option<Achievement> {
        let def = self.get_def(id)?;

        let state = self
            .state
            .entry(id.to_string())
            .or_insert_with(|| AchievementState {
                unlocked: false,
                unlocked_at: None,
                current_progress: 0,
            });

        if state.unlocked {
            return None;
        }

        state.current_progress = state.current_progress.saturating_add(amount);
        let target = def.target_progress.max(1);

        if state.current_progress >= target {
            state.current_progress = target;
            drop(def); // release immutable borrow before unlock()
            self.unlock(id)
        } else {
            self.dirty = true;
            None
        }
    }

    /// 检查成就是否已解锁
    pub fn is_unlocked(&self, id: &str) -> bool {
        self.state.get(id).map(|s| s.unlocked).unwrap_or(false)
    }

    /// 直接解锁成就
    pub fn unlock(&mut self, id: &str) -> Option<Achievement> {
        let def = self.get_def(id)?;
        let state = self
            .state
            .entry(id.to_string())
            .or_insert_with(|| AchievementState {
                unlocked: false,
                unlocked_at: None,
                current_progress: 0,
            });

        if state.unlocked {
            return None;
        }

        state.unlocked = true;
        state.unlocked_at = Some(chrono::Utc::now().to_rfc3339());
        state.current_progress = def.target_progress.max(1);

        let achievement = Achievement::from_parts(id.to_string(), &def, state);
        // 解锁是重要事件，立即保存
        self.save();
        Some(achievement)
    }

    // ========== 内部方法 ==========

    fn get_def(&self, id: &str) -> Option<AchievementDef> {
        // 先查默认，再查动态
        DEFAULT_ACHIEVEMENTS
            .get(id)
            .cloned()
            .or_else(|| self.dynamic_achievements.get(id).cloned())
    }

    pub fn save(&mut self) {
        if let Some(parent) = self.file_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.state) {
            let _ = std::fs::write(&self.file_path, json);
        }
        self.dirty = false;
    }
}
