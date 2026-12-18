//! 内置工具定义。
//!
//! 每个文件一组同类工具（时钟、日程、记忆、场景、角色、文件等），本模块声明子模块、
//! 汇总出聊天侧使用的注册表，并提供多个工具共用的文本语料向量检索；工具系统的运行
//! 部件（注册表、执行器、检索、工具闭环）都在上一级模块。

pub mod background_effect;
pub mod character;
pub mod clock;
pub mod god_agent;
pub mod image_generation;
pub mod letter;
pub mod memory;
pub mod memory_search;
pub mod music;
pub mod read_media_file;
pub mod scene;
pub mod schedule;
pub mod skill_files;
pub mod stage;
pub mod status;
pub mod tool_search;
pub mod weather;
pub mod web_search;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use anyhow::Result;
use tauri::Manager;

use crate::AppState;
use crate::ai_service::embedding::{Embedder, cosine_similarity};
use crate::ai_service::tools::permissions::CONFIG_FILE_NAME;
use crate::ai_service::tools::permissions::ToolPermissionConfig;
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::tools::settings::SharedToolSettings;

use background_effect::SetBackgroundEffect;
use character::{CharacterGetClothes, CharacterList, CharacterSetClothes, CharacterSwitch};
use clock::CurrentTimeTool;
use letter::{LetterList, LetterRead, LetterUpdate, LetterWrite};
use memory::{AddNote, DeleteNote, GetCurrentMemory, UpdateNote};
use music::{SearchMusic, SwitchMusic};
use read_media_file::ReadMediaFileTool;
use scene::{SceneList, SceneSwitch};
use schedule::{AddTodo, DeleteTodo, GetAllSchedule, UpdateTodo};
#[cfg(desktop)]
use skill_files::ExecuteCommand;
use skill_files::{
    DeleteFile, EditFile, Glob, Grep, GrepFiles, ListFiles, ListSkills, ReadFile, ReadSkill,
    SearchFiles, WriteFile,
};
use status::{CurrentStatus, SceneStatus};
use weather::WeatherTool;
use web_search::WebSearchTool;

/// 文本语料向量缓存：文本 -> 归一化向量。语料文本变化后旧条目自然不再命中。
static CORPUS_VECTORS: LazyLock<Mutex<HashMap<String, Vec<f32>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 按与查询的语义相似度给文本语料排序，返回前 top_k 的下标。
/// 嵌入后端不可用或计算失败时返回 None，调用方回退为全部候选。
pub(crate) async fn rank_texts_by_embedding(
    app: &tauri::AppHandle,
    query: &str,
    texts: &[String],
    top_k: usize,
) -> Option<Vec<usize>> {
    let engine = app.state::<AppState>().embedding.clone();
    if !engine.is_enabled() {
        return None;
    }
    let texts = texts.to_vec();
    let query = query.to_string();
    let ranked = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<usize>> {
        let pending: Vec<String> = {
            let cache = CORPUS_VECTORS.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            texts
                .iter()
                .filter(|text| !cache.contains_key(*text))
                .cloned()
                .collect()
        };
        if !pending.is_empty() {
            let vectors = engine.embed_batch(&pending)?;
            let mut cache = CORPUS_VECTORS.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
            cache.extend(pending.into_iter().zip(vectors));
        }
        let query_vec = engine.embed(&query)?;
        let cache = CORPUS_VECTORS.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut scored: Vec<(usize, f32)> = texts
            .iter()
            .enumerate()
            .filter_map(|(i, text)| {
                cache
                    .get(text)
                    .map(|v| (i, cosine_similarity(&query_vec, v)))
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(scored.into_iter().take(top_k).map(|(i, _)| i).collect())
    })
    .await;
    match ranked {
        Ok(Ok(indices)) => Some(indices),
        Ok(Err(e)) => {
            tracing::warn!("[RAG] 语料检索失败，回退为全部候选: {e:#}");
            None
        },
        Err(e) => {
            tracing::warn!("[RAG] 语料检索任务异常: {e}");
            None
        },
    }
}

/// 创建并注册所有内置聊天工具。
pub fn built_in_registry(
    app: tauri::AppHandle,
    role_names: impl IntoIterator<Item = (String, String)>,
    tool_settings: SharedToolSettings,
) -> Result<ToolRegistry> {
    let data_dir = crate::api::data_dir();
    let registry = ToolRegistry::new();
    registry.register(Arc::new(image_generation::GenerateImage(app)))?;
    registry.register(Arc::new(CurrentTimeTool))?;
    registry.register(Arc::new(WebSearchTool::new(tool_settings.clone())))?;
    // Tool RAG 的检索入口：常驻下发（且不归任何设置分组，语义就是「总是可用」），
    // 让它在注册顺序里紧随网页搜索，两者都是常驻工具。
    registry.register(Arc::new(tool_search::ToolSearch))?;
    registry.register(Arc::new(GetAllSchedule))?;
    registry.register(Arc::new(AddTodo))?;
    registry.register(Arc::new(UpdateTodo))?;
    registry.register(Arc::new(DeleteTodo))?;
    registry.register(Arc::new(GetCurrentMemory))?;
    registry.register(Arc::new(memory_search::MemorySearch))?;
    registry.register(Arc::new(AddNote))?;
    registry.register(Arc::new(UpdateNote))?;
    registry.register(Arc::new(DeleteNote))?;
    registry.register(Arc::new(LetterList))?;
    registry.register(Arc::new(LetterRead))?;
    registry.register(Arc::new(LetterWrite))?;
    registry.register(Arc::new(LetterUpdate))?;
    registry.register(Arc::new(CurrentStatus))?;
    registry.register(Arc::new(SceneStatus))?;
    registry.register(Arc::new(SceneList))?;
    registry.register(Arc::new(SceneSwitch))?;
    registry.register(Arc::new(SetBackgroundEffect))?;
    registry.register(Arc::new(SearchMusic))?;
    registry.register(Arc::new(SwitchMusic { by_agent: false }))?;
    registry.register(Arc::new(WeatherTool))?;
    registry.register(Arc::new(CharacterList))?;
    registry.register(Arc::new(CharacterSwitch))?;
    registry.register(Arc::new(CharacterGetClothes))?;
    registry.register(Arc::new(CharacterSetClothes))?;
    registry.register(Arc::new(ListSkills))?;
    registry.register(Arc::new(ReadSkill))?;
    registry.register(Arc::new(ReadMediaFileTool::new(tool_settings.clone())))?;
    registry.register(Arc::new(ListFiles::new(tool_settings.clone())))?;
    registry.register(Arc::new(ReadFile::new(tool_settings.clone())))?;
    registry.register(Arc::new(WriteFile::new(tool_settings.clone())))?;
    registry.register(Arc::new(DeleteFile::new(tool_settings.clone())))?;
    registry.register(Arc::new(EditFile::new(tool_settings.clone())))?;
    registry.register(Arc::new(SearchFiles::new(tool_settings.clone())))?;
    registry.register(Arc::new(GrepFiles::new(tool_settings.clone())))?;
    registry.register(Arc::new(Glob::new(tool_settings.clone())))?;
    registry.register(Arc::new(Grep::new(tool_settings.clone())))?;
    // Android/iOS 没有稳定、可审批的桌面 shell 环境。移动端不注册命令工具，
    // 避免模型选中 execute_command 后才得到系统级执行失败。
    #[cfg(desktop)]
    registry.register(Arc::new(ExecuteCommand::new(tool_settings.clone())))?;
    let mut permissions = ToolPermissionConfig::load_or_create(
        &data_dir,
        registry
            .definitions()
            .into_iter()
            .map(|definition| definition.function.name),
    )?;
    permissions.set_available_tools(
        registry
            .definitions()
            .into_iter()
            .map(|definition| definition.function.name)
            .collect(),
    );
    permissions.initialize_characters(&data_dir, role_names.into_iter().map(|(_, name)| name))?;
    // 启动时按用户配置同步各工具权限：已启用的工具组/web_search 放开给
    // default 角色组（新建配置的 default 组默认关闭）。
    tool_settings.get().sync_to_permissions(&mut permissions);
    // 覆盖写 available_tools 展示列表（仅展示，运行时不被读取）
    permissions.save(&data_dir.join(CONFIG_FILE_NAME))?;
    registry.set_permissions(permissions);
    Ok(registry)
}
