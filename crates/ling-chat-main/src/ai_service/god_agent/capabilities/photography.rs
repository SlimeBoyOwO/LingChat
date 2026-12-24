//! 摄影 Agent：读最近台词、当前场景与入镜角色的服装描述（模型支持识图时附主窗口截图），
//! 使用生图适配器提供的格式构图。
//! 手动触发，结果先暂存，收藏才入相册。

mod description;
mod prompt;
mod settings;
mod tags;

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Context, Result, anyhow, ensure};
use base64::Engine;
use serde::Serialize;
use tauri::AppHandle;
use tokio::sync::Mutex;

use super::super::config::{GodTier, god_agent_vision_provider};
use super::super::core::{GodAgentCore, tail_lines};
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::scene_store::SceneStore;
use crate::ai_service::image_generation::album::{self, AlbumCharacter, AlbumLine, AlbumPhoto};
use crate::ai_service::image_generation::{self, ImageGenerationSettings, ImagePromptFormat};
use crate::ai_service::llm::slot_snapshot;
use crate::ai_service::types::{GameLine, LlmMessage};
use crate::db::entities::line::LineAttribute;
use crate::utils::image::image_bytes_to_native_data_url;

pub use prompt::PhotoPrompt;
pub use settings::{PhotographyChange, PhotographySettings};

/// 可入镜的在场角色。
#[derive(Clone, Serialize)]
pub struct PhotoSubject {
    pub role_id: i32,
    pub name: String,
    pub folder: String,
    pub clothes: String,
    /// 角色卡里当前服装的文字描述。
    #[serde(skip)]
    pub outfit: String,
}

impl PhotoSubject {
    pub(crate) fn portrait_path(&self) -> Result<String> {
        crate::api::character::get_avatar_file(
            self.folder.clone(),
            "正常".into(),
            self.clothes.clone(),
        )
        .map_err(|e| anyhow!("找不到 {} 的立绘：{e}", self.name))
    }
}

fn prompt_format(settings: &ImageGenerationSettings) -> Result<ImagePromptFormat> {
    image_generation::prompt_format(settings)?
        .context("摄影需要 NovelAI、Codex 订阅或已选择 GPT Image 模型的兼容供应商")
}

/// 构图所需的现场快照，在 GameStatus 锁内采集。
pub struct PhotoView {
    pub scene_id: Option<String>,
    /// 天气描述：现实天气摘要优先，其次天气特效名。
    pub weather: String,
    pub subjects: Vec<PhotoSubject>,
    lines: Vec<(String, String)>,
}

impl PhotoView {
    pub fn capture(gs: &GameStatus, window: usize) -> Self {
        let lines = tail_lines(gs, window)
            .iter()
            .filter(|line| !matches!(line.attribute(), LineAttribute::Tool))
            .map(|line| (speaker_name(gs, line), line.base.content.trim().to_string()))
            .filter(|(_, content)| !content.is_empty())
            .collect();
        Self {
            scene_id: gs.current_scene_id.clone(),
            weather: crate::ai_service::tools::builtin::weather::current_weather_text(gs)
                .unwrap_or_default(),
            subjects: subjects(gs),
            lines,
        }
    }

    /// 最近 n 句台词，随照片存入相册；去掉 {} 包裹的系统提醒与旁白注入，剩下为空的整句跳过。
    pub fn recent_lines(&self, n: usize) -> Vec<AlbumLine> {
        let lines: Vec<AlbumLine> = self
            .lines
            .iter()
            .filter_map(|(speaker, content)| {
                let content = strip_braced(content);
                (!content.is_empty()).then(|| AlbumLine {
                    speaker: speaker.clone(),
                    content,
                })
            })
            .collect();
        let skip = lines.len().saturating_sub(n);
        lines.into_iter().skip(skip).collect()
    }
}

/// 删除 {} 包裹的片段（可嵌套），保留其余文字。
fn strip_braced(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {},
        }
    }
    out.trim().to_string()
}

fn speaker_name(gs: &GameStatus, line: &GameLine) -> String {
    let role_id = line.sender_role_id().unwrap_or(0);
    match line.attribute() {
        LineAttribute::User if role_id == 0 => "旁白".into(),
        LineAttribute::User => line
            .base
            .display_name
            .clone()
            .unwrap_or_else(|| gs.player.user_name.clone()),
        _ => line
            .base
            .display_name
            .clone()
            .unwrap_or_else(|| "角色".into()),
    }
}

/// 在场 NPC，舞台上的排前面。
fn subjects(gs: &GameStatus) -> Vec<PhotoSubject> {
    let mut ids: Vec<i32> = gs
        .present_role_ids
        .iter()
        .copied()
        .filter(|id| *id != 0)
        .collect();
    ids.sort_by_key(|id| (!gs.onstage_role_ids.contains(id), *id));
    ids.into_iter()
        .filter_map(|id| {
            let role = gs.role_manager.get_loaded(id)?;
            let folder = role.settings.character_folder.trim().to_string();
            if folder.is_empty() {
                return None;
            }
            Some(PhotoSubject {
                role_id: id,
                name: role
                    .display_name
                    .clone()
                    .unwrap_or_else(|| role.settings.ai_name.clone()),
                folder,
                clothes: role.current_clothes.clone(),
                outfit: outfit_description(role.settings.clothes.as_ref(), &role.current_clothes),
            })
        })
        .collect()
}

/// 按服装名在角色卡的服装列表里找描述；默认服装的几种写法视为同一套。
fn outfit_description(list: Option<&Vec<HashMap<String, String>>>, current: &str) -> String {
    let is_default = |name: &str| matches!(name.trim(), "" | "default" | "默认");
    list.into_iter()
        .flatten()
        .find(|item| {
            item.get("name").is_some_and(|name| {
                name.trim() == current.trim() || (is_default(name) && is_default(current))
            })
        })
        .and_then(|item| item.get("prompt"))
        .map(|prompt| prompt.trim().to_string())
        .unwrap_or_default()
}

/// 摄影请求载荷：场景名称、场景描述（含天气与时间）、入镜角色服装、最近对话与额外要求。
fn build_payload(
    view: &PhotoView,
    cast: &[&PhotoSubject],
    scene_name: &str,
    scene_description: &str,
    time: Option<&str>,
    extra: &str,
) -> String {
    let mut description = vec![if scene_description.is_empty() {
        "未知".to_string()
    } else {
        scene_description.to_string()
    }];
    if !view.weather.is_empty() {
        description.push(format!("天气：{}", view.weather));
    }
    if let Some(time) = time {
        description.push(format!("时间：{time}"));
    }
    let dialog = if view.lines.is_empty() {
        "（暂无对话）".to_string()
    } else {
        view.lines
            .iter()
            .map(|(name, content)| format!("{name}: {content}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let scene_name = if scene_name.is_empty() {
        "未知"
    } else {
        scene_name
    };
    let cast = if cast.is_empty() {
        "（无，只拍场景）".to_string()
    } else {
        cast.iter()
            .map(|s| {
                let outfit = if s.outfit.is_empty() {
                    "暂无服装描述"
                } else {
                    &s.outfit
                };
                format!("- {}（当前服装：{}）：{outfit}", s.name, s.clothes)
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut payload = format!(
        "当前场景名称：{scene_name}\n当前场景描述：{}\n入镜角色（按画面中从左到右的站位）：\n{cast}\n最近对话内容：\n{dialog}",
        description.join("，")
    );
    let extra = extra.trim();
    if !extra.is_empty() {
        payload.push_str(&format!("\n拍摄要求：{extra}"));
    }
    payload
}

/// 去掉模型偶尔包裹的代码块围栏与首尾空白。
fn clean_output(output: &str) -> String {
    let trimmed = output.trim();
    let inner = trimmed
        .strip_prefix("```")
        .map(|rest| rest.split_once('\n').map_or("", |(_, body)| body))
        .map(|body| body.trim_end().strip_suffix("```").unwrap_or(body))
        .unwrap_or(trimmed);
    inner.trim().to_string()
}

/// 构图是否附带截图：开启了截图选项且上帝 Agent 模型支持识图（截图目前仅 Windows 可用）。
pub fn screenshot_enabled(app: &AppHandle) -> bool {
    cfg!(target_os = "windows")
        && image_generation::profiles::load(app)
            .photography
            .use_screenshot
        && god_agent_vision_provider(app).is_some()
}

/// 按上帝 Agent 模型的压缩设置把图片转成 data URL；模型不支持识图时返回 None。
async fn vision_data_url(app: &AppHandle, bytes: Vec<u8>) -> Option<String> {
    let provider = god_agent_vision_provider(app)?;
    let compress = provider.native_image_compress();
    let auto_compress = crate::config::app_config::AppConfig::load(app)
        .map(|c| c.auto_compress_image)
        .unwrap_or(true);
    tokio::task::spawn_blocking(move || {
        image_bytes_to_native_data_url(&bytes, compress, auto_compress)
    })
    .await
    .ok()
    .flatten()
}

/// 前端拍下的截图；读不到则本次构图不附截图。
async fn screenshot_data_url(app: &AppHandle, path: &str) -> Option<String> {
    let bytes = tokio::fs::read(path)
        .await
        .inspect_err(|e| tracing::warn!("[摄影] 读取截图失败，本次构图不附截图：{e}"))
        .ok()?;
    vision_data_url(app, bytes).await
}

/// 入镜角色的正常立绘，让识图模型分清每个人的长相；按入镜顺序，取不到的角色跳过。
async fn portrait_messages(app: &AppHandle, cast: &[&PhotoSubject]) -> Vec<LlmMessage> {
    if god_agent_vision_provider(app).is_none() {
        return Vec::new();
    }
    let mut messages = Vec::new();
    for subject in cast {
        let Ok(path) = subject.portrait_path() else {
            continue;
        };
        let Ok(bytes) = tokio::fs::read(&path).await else {
            continue;
        };
        if let Some(url) = vision_data_url(app, bytes).await {
            messages.push(LlmMessage::user_with_image(
                format!("入镜角色「{}」的立绘：", subject.name),
                url,
            ));
        }
    }
    messages
}

/// 调上帝 Agent 模型为当前现场构图；`role_ids` 为入镜角色，`screenshot` 为截图路径。
pub async fn compose(
    app: &AppHandle,
    core: &GodAgentCore,
    view: &PhotoView,
    role_ids: &[i32],
    time: Option<String>,
    extra: &str,
    screenshot: Option<String>,
    expected_profile_id: &str,
) -> Result<PhotoPrompt> {
    let library = image_generation::profiles::load(app);
    let format = prompt_format(library.settings_for(Some(expected_profile_id))?)?;
    let llm = slot_snapshot(core.slot(GodTier::Medium))
        .await
        .ok_or_else(|| anyhow!("上帝Agent LLM 未配置"))?;
    let scene = match view.scene_id.as_deref() {
        Some(id) => SceneStore::new(&crate::api::data_dir())
            .find_by_id(id)
            .ok()
            .flatten(),
        None => None,
    };
    let (scene_name, scene_description) = scene
        .map(|s| (s.name, s.description.trim().to_string()))
        .unwrap_or_default();
    let cast: Vec<&PhotoSubject> = view
        .subjects
        .iter()
        .filter(|s| role_ids.contains(&s.role_id))
        .collect();
    let payload = build_payload(
        view,
        &cast,
        &scene_name,
        &scene_description,
        time.as_deref(),
        extra,
    );
    let screenshot = match screenshot {
        Some(path) => screenshot_data_url(app, &path).await,
        None => None,
    };
    let mut messages = vec![LlmMessage::system(format.instructions())];
    messages.extend(portrait_messages(app, &cast).await);
    tracing::info!(
        "[摄影] 构图：入镜 {} 人，附立绘 {} 张，附截图={}",
        cast.len(),
        messages.len() - 1,
        screenshot.is_some()
    );
    messages.push(match screenshot {
        Some(url) => LlmMessage::user_with_image(payload, url),
        None => LlmMessage::user(payload),
    });
    let output = clean_output(&llm.complete(&messages).await?);
    ensure!(!output.is_empty(), "摄影 Agent 没有输出构图内容");
    tracing::info!("[摄影] 构图结果：{output}");
    Ok(format.parse(output, &cast))
}

struct PendingPhoto {
    png: Vec<u8>,
    characters: Vec<AlbumCharacter>,
    scene_name: String,
    prompt: String,
    lines: Vec<AlbumLine>,
}

static PENDING: LazyLock<Mutex<Option<PendingPhoto>>> = LazyLock::new(|| Mutex::new(None));

/// 拍摄并暂存待收藏照片，返回 PNG 的 data URL。
pub async fn shoot(
    app: &AppHandle,
    prompt: &PhotoPrompt,
    subjects: &[PhotoSubject],
    scene_name: String,
    lines: Vec<AlbumLine>,
    expected_profile_id: &str,
) -> Result<String> {
    let library = image_generation::profiles::load(app);
    let mut settings = library.settings_for(Some(expected_profile_id))?.clone();
    let (request, album_prompt) = prompt
        .prepare(&mut settings, &library.photography, subjects)
        .await?;
    let (png, _) = image_generation::render(settings, &request).await?;
    let url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    );
    *PENDING.lock().await = Some(PendingPhoto {
        png,
        characters: subjects
            .iter()
            .map(|s| AlbumCharacter {
                folder: s.folder.clone(),
                name: s.name.clone(),
            })
            .collect(),
        scene_name,
        prompt: album_prompt,
        lines,
    });
    Ok(url)
}

/// 把待收藏照片写入相册；`title` 为空时用入镜角色名，没有角色则用场景名。
pub async fn save_pending(title: &str) -> Result<AlbumPhoto> {
    let pending = PENDING.lock().await.take().context("没有可收藏的照片")?;
    let png = pending.png;
    let characters = pending.characters;
    let (scene_name, prompt, lines) = (pending.scene_name, pending.prompt, pending.lines);
    let title = default_title(title, &characters, &scene_name);
    tokio::task::spawn_blocking(move || {
        album::add(&png, title, characters, scene_name, prompt, lines)
    })
    .await
    .context("写入相册失败")?
}

fn default_title(title: &str, characters: &[AlbumCharacter], scene_name: &str) -> String {
    let title: String = title.trim().chars().take(64).collect();
    if !title.is_empty() {
        return title;
    }
    let names = characters
        .iter()
        .map(|c| c.name.as_str())
        .collect::<Vec<_>>()
        .join("、");
    if names.is_empty() {
        scene_name.to_string()
    } else {
        names
    }
}

pub async fn discard_pending() {
    PENDING.lock().await.take();
}

/// 场景名，供照片元数据使用。
pub fn scene_name(scene_id: Option<&str>) -> String {
    scene_id
        .and_then(|id| {
            SceneStore::new(&crate::api::data_dir())
                .find_by_id(id)
                .ok()
                .flatten()
        })
        .map(|s| s.name)
        .unwrap_or_default()
}
