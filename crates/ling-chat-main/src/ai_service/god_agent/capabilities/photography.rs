//! 摄影 Agent：读最近台词与当前场景，产出描述构图与氛围的 NovelAI tags，
//! 拼上固有画风前缀并以在场角色立绘作准确参考出图。手动触发，结果先暂存，收藏才入相册。

use std::sync::LazyLock;

use anyhow::{Context, Result, anyhow, ensure};
use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

use super::super::core::{GodAgentCore, tail_lines};
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::scene_store::SceneStore;
use crate::ai_service::image_generation::album::{self, AlbumCharacter, AlbumPhoto};
use crate::ai_service::image_generation::{self, GenerateImageRequest};
use crate::ai_service::llm::slot_snapshot;
use crate::ai_service::types::{GameLine, LlmMessage};
use crate::db::entities::line::LineAttribute;

/// 准确参考一次最多带的角色数。
const MAX_REFERENCES: usize = 4;

const SYSTEM_PROMPT: &str = "你是一个摄影Agent，需要在当前对话场景中，输出 AI Tag 描绘出当前场景的图片，其中：

1. 不要输出人物的服饰，性别，或者任何有关人物的提示词
2. 主要输出内容为当前场景的描述，构图，人物动作，表情，摄影视角，氛围等
   以下是参考：
   sitting beneath a blooming cherry tree in a quiet courtyard, portrait composition, cowboy shot from head to ankles, slightly left of center, head in the upper third, sitting with her knees drawn together and both hands resting in her lap, looking directly at the viewer with a light smile, gentle expression, the cherry tree above her with pale blossoms that spill across the upper frame, loose petals drift down and settle on her shoulders and lap, a low stone wall and weathered bench sit behind her, soft grass and fallen petals cover the ground, diffused spring light, pale pink and cream palette, delicate and still, from side

参考这里的ai tags，描绘其他类似场景的有意思的构图。只输出AI Tag，不要输出任何其他内容。无特殊需求不要用广视角，突出人物主体，如果人物在和主角对话则加个 looking at viewer,
竟可能多用短词而不是句子类型的 tag， 贴合当前聊天内容。";

/// 可入镜的在场角色。
#[derive(Clone, Serialize)]
pub struct PhotoSubject {
    pub role_id: i32,
    pub name: String,
    pub folder: String,
    pub clothes: String,
}

/// 构图所需的现场快照，在 GameStatus 锁内采集。
pub struct PhotoView {
    pub scene_id: Option<String>,
    pub weather: String,
    pub subjects: Vec<PhotoSubject>,
    lines: Vec<(String, String)>,
}

impl PhotoView {
    pub fn capture(gs: &GameStatus, window: usize) -> Self {
        let lines = tail_lines(gs, window)
            .iter()
            .map(|line| (speaker_name(gs, line), line.base.content.trim().to_string()))
            .filter(|(_, content)| !content.is_empty())
            .collect();
        Self {
            scene_id: gs.current_scene_id.clone(),
            weather: gs.weather_effect.trim().to_string(),
            subjects: subjects(gs),
            lines,
        }
    }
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
            })
        })
        .collect()
}

/// 摄影请求载荷：场景名称、场景描述（含天气与时间）、最近对话与额外要求。
fn build_payload(
    view: &PhotoView,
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
    if !view.weather.is_empty() && view.weather != "None" {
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
    let mut payload = format!(
        "当前场景名称：{scene_name}\n当前场景描述：{}\n最近对话内容：\n{dialog}",
        description.join("，")
    );
    let extra = extra.trim();
    if !extra.is_empty() {
        payload.push_str(&format!("\n拍摄要求：{extra}"));
    }
    payload
}

/// 去掉模型偶尔包裹的代码块围栏与首尾空白。
fn clean_tags(output: &str) -> String {
    let trimmed = output.trim();
    let inner = trimmed
        .strip_prefix("```")
        .map(|rest| rest.split_once('\n').map_or("", |(_, body)| body))
        .map(|body| body.trim_end().strip_suffix("```").unwrap_or(body))
        .unwrap_or(trimmed);
    inner.trim().to_string()
}

fn join_prompt(prefix: &str, tags: &str) -> String {
    let prefix = prefix.trim().trim_end_matches([',', '，']).trim_end();
    if prefix.is_empty() {
        tags.trim().to_string()
    } else {
        format!("{prefix}, {}", tags.trim())
    }
}

/// 调上帝 Agent 模型为当前现场构图。
pub async fn compose(
    core: &GodAgentCore,
    view: &PhotoView,
    time: Option<String>,
    extra: &str,
) -> Result<String> {
    let llm = slot_snapshot(&core.llm)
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
    let payload = build_payload(
        view,
        &scene_name,
        &scene_description,
        time.as_deref(),
        extra,
    );
    let messages = [LlmMessage::system(SYSTEM_PROMPT), LlmMessage::user(payload)];
    let tags = clean_tags(&llm.complete(&messages).await?);
    ensure!(!tags.is_empty(), "摄影 Agent 没有输出 tags");
    Ok(tags)
}

struct PendingPhoto {
    png: Vec<u8>,
    characters: Vec<AlbumCharacter>,
    scene_name: String,
    prompt: String,
}

static PENDING: LazyLock<Mutex<Option<PendingPhoto>>> = LazyLock::new(|| Mutex::new(None));

/// 拍摄：前缀 + tags 出图，暂存为待收藏照片，返回 PNG 的 data URL。
pub async fn shoot(
    app: &AppHandle,
    tags: &str,
    subjects: &[PhotoSubject],
    scene_name: String,
) -> Result<String> {
    ensure!(!tags.trim().is_empty(), "请先构图或填写 tags");
    let (mut settings, photo) = app.state::<crate::AppState>().tool_settings.read(|file| {
        let profiles = &file.image_generation;
        profiles
            .settings_for(None)
            .map(|settings| (settings.clone(), profiles.photography.clone()))
    })?;
    ensure!(
        settings.provider == "novelai",
        "摄影目前仅支持 NovelAI，请在生图设置中切换供应商"
    );
    settings.novelai.width = photo.width;
    settings.novelai.height = photo.height;
    let mut references = Vec::new();
    if photo.use_references {
        for subject in subjects.iter().take(MAX_REFERENCES) {
            let path = crate::api::character::get_avatar_file(
                subject.folder.clone(),
                "正常".into(),
                subject.clothes.clone(),
            )
            .map_err(|e| anyhow!("找不到 {} 的立绘：{e}", subject.name))?;
            let bytes = tokio::fs::read(&path)
                .await
                .with_context(|| format!("读取 {} 的立绘失败", subject.name))?;
            references.push(bytes);
        }
    }
    let prompt = join_prompt(&photo.prefix_tags, tags);
    let request = GenerateImageRequest {
        prompt: prompt.clone(),
        negative_prompt: None,
        name: String::new(),
        apply_background: false,
        reference_image: None,
        character_references: references,
    };
    let (png, _model) = image_generation::render(settings, &request).await?;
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
        prompt,
    });
    Ok(url)
}

/// 把待收藏照片写入相册。
pub async fn save_pending() -> Result<AlbumPhoto> {
    let pending = PENDING.lock().await.take().context("没有可收藏的照片")?;
    let png = pending.png;
    let characters = pending.characters;
    let (scene_name, prompt) = (pending.scene_name, pending.prompt);
    tokio::task::spawn_blocking(move || album::add(&png, characters, scene_name, prompt))
        .await
        .context("写入相册失败")?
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
