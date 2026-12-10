//! 摄影 Agent：读最近台词、当前场景与入镜角色的服装描述（模型支持识图时附主窗口截图），
//! 按生图供应商生成 NovelAI tags 或 ChatGPT Image 的自然语言描述。
//! 手动触发，结果先暂存，收藏才入相册。

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio::sync::Mutex;

use super::super::config::{GodTier, god_agent_vision_provider};
use super::super::core::{GodAgentCore, tail_lines};
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::scene_store::SceneStore;
use crate::ai_service::image_generation::album::{self, AlbumCharacter, AlbumLine, AlbumPhoto};
use crate::ai_service::image_generation::{
    self, CODEX_MAX_REFERENCE_BYTES, CODEX_MAX_REFERENCES, GenerateImageRequest,
    ImageGenerationSettings, PhotographySettings,
};
use crate::ai_service::llm::slot_snapshot;
use crate::ai_service::types::{GameLine, LlmMessage};
use crate::db::entities::line::LineAttribute;
use crate::utils::image::image_bytes_to_native_data_url;

/// 准确参考一次最多带的角色数。
const MAX_REFERENCES: usize = 4;

const NOVELAI_PROMPT: &str = "你是一个摄影Agent，需要在当前对话场景中，输出 AI Tag 描绘出当前场景的图片，其中：

1. 按行输出，格式固定：第一行以「画面:」开头，写人数（如 1girl, 2girls, 1boy, solo）以及整体的场景、构图、摄影视角、光线与氛围；之后每个入镜角色单独一行，以「角色名:」开头（角色名与入镜角色列表完全一致，按列表顺序输出，列表顺序就是画面中从左到右的站位），写该角色的体型与形态（如 girl, loli, petite, cute）、发型发色、瞳色、服饰、动作、表情和视线。每个角色的外观只依据该角色自己的服装描述与立绘，不得套用其他角色的外观；既没有服装描述也没有立绘的角色不写发色、瞳色与服饰。服饰依据提供的角色服装描述转写成 tag；如果最近对话内容表明角色已经换了衣服、与服装描述不符，以对话内容为准。tag 一律使用英文。没有入镜角色时只输出「画面:」一行，不写人物 tag。
2. 画面行写当前场景的描述，构图，摄影视角，氛围等；人物的动作与表情写在对应的角色行
3. 如果附带了入镜角色的立绘，以立绘确认每个角色的长相（发型、发色、瞳色、服装颜色和种类）。如果附带了当前游戏画面截图，可参考其中的场景与氛围；
   以下是参考（假设入镜角色名为「小雪」）：
画面: 1girl, solo, sitting beneath a blooming cherry tree in a quiet courtyard, portrait composition, cowboy shot from head to ankles, slightly left of center, head in the upper third, the cherry tree above with pale blossoms that spill across the upper frame, loose petals drift down, a low stone wall and weathered bench in background, soft grass and fallen petals cover the ground, diffused spring light, pale pink and cream palette, delicate and still, from side
小雪: girl, petite, cute, white sundress, black and gold straw hat, sitting with knees drawn together, both hands resting in lap, petals on shoulders and lap, looking at viewer, light smile

人物的动作和表情不要参考参考图中的，要符合当前对话内容。参考图仅参考人物服装，此刻的表情（仅供参考，允许根据实际对话内容使用更贴合的表情，表情只用一个词描述，不要太多），和背景氛围。
参考这里的ai tags，描绘其他类似场景的有意思的构图。只按上述格式输出 AI Tag，不要输出任何其他内容。无特殊需求不要用广视角，突出人物主体，如果人物在和主角对话则加个 looking at viewer,
注意，如果你的拍摄角度不包含某些服饰（比如如果只拍脸，上半身之类的）则提示词不要包含拍不到的服饰内容（比如upper body且 standing 则不描述脚部服饰比如鞋子或者袜子。
给出的tags要符合场景且有灵动感，比如在和她一起看星星则场景应该是她在我的旁边近距离拍摄仰望天空。要代入角色，摄影师的视角。作图要符合当前内容，而不是从插画的构图思想出发。
竟可能多用短词而不是句子类型的 tag， 贴合当前聊天内容。";

const CHATGPT_IMAGE_PROMPT: &str = "你是摄影 Agent。为当前对话中的一个瞬间写一段可直接交给 ChatGPT Image 的自然语言画面描述，只输出正文。
先选出符合对话和拍摄要求的一瞬，描述正在发生的动作。写清镜头能看到的身体朝向、重心或支撑点、手和物件或人物怎样接触，以及视线落在哪里。站立时交代承重，坐下或倚靠时交代身体依靠的位置；多人各有自己的动作和视线。动作与表情要符合心情和当时的情境，安静的场面可以只有一次回头或手指轻触。拍摄要求明确指定姿势、表情或看镜头时，以它为准。
按入镜顺序从左到右写清每个人可见的辨识特征。用具体形状和颜色描述立绘里的脸型和瞳色、发型和发色渐变、发饰，以及角、翅膀、尾巴等标志性特征。写清当前服装的轮廓、主辅配色和醒目的饰件。用各自的立绘和服装描述区分人物，缺少依据的特征省略。明确换装时写出新服装，保留角色自身的辨识特征。
选择能看清动作和人物关系的镜头距离、角度和取景，再补充环境和光线。立绘提供外观、比例、线条和上色风格，截图提供场景信息，人物姿势由当前事件和拍摄要求决定。没有入镜角色时只描述场景。画面不出现游戏界面、台词文字或水印。";

const CODEX_PORTRAIT_PROMPT: &str = "以各张立绘作为对应角色的身份、服装和画风参考，保留脸部特征、瞳色、发型发色、身形比例、配饰、服装轮廓与配色，以及角、翅膀、尾巴等辨识特征。沿用原立绘的线条和上色风格，描述明确要求换装时保留角色其余特征。没有参考图的角色按文字描绘。
根据画面描述独立设计身体朝向、动作、表情和取景，以本次指定的姿势与视线为准。动作没有写明时，从场景选择一个自然的瞬间，让人物有可信的重心和支撑，身体朝向、手势与视线呼应正在做的事。安静场景保留细微动作。";

enum PhotoPromptFormat {
    Tags,
    Description,
}

fn prompt_format(settings: &ImageGenerationSettings) -> Result<PhotoPromptFormat> {
    match settings.provider.as_str() {
        "novelai" => Ok(PhotoPromptFormat::Tags),
        "codex" => Ok(PhotoPromptFormat::Description),
        "openai-compatible"
            if settings.model.starts_with("gpt-image-")
                || settings.model.starts_with("chatgpt-image-") =>
        {
            Ok(PhotoPromptFormat::Description)
        }
        _ => bail!("摄影需要 NovelAI、Codex 订阅或已选择 GPT Image 模型的兼容供应商"),
    }
}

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

#[derive(Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum PhotoPrompt {
    Tags(PhotoTags),
    Description { description: String },
}

/// 画面 tags 与逐角色 tags；角色 tags 进 NovelAI 的角色提示词。
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PhotoTags {
    pub scene: String,
    pub characters: Vec<CharacterTags>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CharacterTags {
    pub role_id: i32,
    pub name: String,
    pub tags: String,
}

impl PhotoTags {
    fn is_empty(&self) -> bool {
        self.scene.trim().is_empty() && self.characters.iter().all(|c| c.tags.trim().is_empty())
    }

    /// 存进相册的文本：画面一行，每个角色一行。
    fn describe(&self, prompt: &str) -> String {
        let mut text = prompt.to_string();
        for c in self.characters.iter().filter(|c| !c.tags.trim().is_empty()) {
            text.push_str(&format!("\n{}: {}", c.name, c.tags.trim()));
        }
        text
    }
}

/// 按「画面: …」「角色名: …」逐行解析；没有行首标记的内容接到上一段，全无标记时整体视为画面。
fn parse_tags(output: &str, cast: &[&PhotoSubject]) -> PhotoTags {
    let mut tags = PhotoTags {
        scene: String::new(),
        characters: cast
            .iter()
            .map(|s| CharacterTags {
                role_id: s.role_id,
                name: s.name.clone(),
                tags: String::new(),
            })
            .collect(),
    };
    let mut current: Option<usize> = None;
    for line in output.lines() {
        let line = line.trim().trim_start_matches(['-', '*']).trim();
        if line.is_empty() {
            continue;
        }
        let split = line
            .split_once([':', '：'])
            .map(|(key, rest)| (key.trim().trim_matches(['「', '」', '*']), rest.trim()));
        let body = match split {
            Some(("画面", rest)) => {
                current = None;
                rest
            },
            Some((key, rest))
                if let Some(i) = tags.characters.iter().position(|c| c.name == key) =>
            {
                current = Some(i);
                rest
            },
            _ => line,
        };
        let target = match current {
            Some(i) => &mut tags.characters[i].tags,
            None => &mut tags.scene,
        };
        if !target.is_empty() && !body.is_empty() {
            target.push_str(", ");
        }
        target.push_str(body);
    }
    tags
}

fn join_prompt(prefix: &str, tags: &str) -> String {
    let prefix = prefix.trim().trim_end_matches([',', '，']).trim_end();
    if prefix.is_empty() {
        tags.trim().to_string()
    } else {
        format!("{prefix}, {}", tags.trim())
    }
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

fn portrait_path(subject: &PhotoSubject) -> Result<String> {
    crate::api::character::get_avatar_file(
        subject.folder.clone(),
        "正常".into(),
        subject.clothes.clone(),
    )
    .map_err(|e| anyhow!("找不到 {} 的立绘：{e}", subject.name))
}

/// 入镜角色的正常立绘，让识图模型分清每个人的长相；按入镜顺序，取不到的角色跳过。
async fn portrait_messages(app: &AppHandle, cast: &[&PhotoSubject]) -> Vec<LlmMessage> {
    if god_agent_vision_provider(app).is_none() {
        return Vec::new();
    }
    let mut messages = Vec::new();
    for subject in cast {
        let Ok(path) = portrait_path(subject) else {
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
    let instructions = match format {
        PhotoPromptFormat::Tags => NOVELAI_PROMPT,
        PhotoPromptFormat::Description => CHATGPT_IMAGE_PROMPT,
    };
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
    let mut messages = vec![LlmMessage::system(instructions)];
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
    Ok(match format {
        PhotoPromptFormat::Tags => PhotoPrompt::Tags(parse_tags(&output, &cast)),
        PhotoPromptFormat::Description => PhotoPrompt::Description {
            description: output,
        },
    })
}

struct PendingPhoto {
    png: Vec<u8>,
    characters: Vec<AlbumCharacter>,
    scene_name: String,
    prompt: String,
    lines: Vec<AlbumLine>,
}

static PENDING: LazyLock<Mutex<Option<PendingPhoto>>> = LazyLock::new(|| Mutex::new(None));

async fn novelai_request(
    photo: &PhotographySettings,
    tags: &PhotoTags,
    subjects: &[PhotoSubject],
) -> Result<GenerateImageRequest> {
    ensure!(!tags.is_empty(), "请先构图或填写 tags");
    // 角色提示词与参考图同序（即画面从左到右）：参考图按角色提示词的顺序排，未构图的角色排最后。
    let prompted: Vec<&CharacterTags> = tags
        .characters
        .iter()
        .filter(|c| !c.tags.trim().is_empty())
        .collect();
    let mut ordered: Vec<&PhotoSubject> = subjects.iter().collect();
    ordered.sort_by_key(|s| {
        prompted
            .iter()
            .position(|c| c.role_id == s.role_id)
            .unwrap_or(usize::MAX)
    });
    let mut references = Vec::new();
    if photo.use_references {
        for subject in ordered.iter().take(MAX_REFERENCES) {
            let path = portrait_path(subject)?;
            let bytes = tokio::fs::read(&path)
                .await
                .with_context(|| format!("读取 {} 的立绘失败", subject.name))?;
            references.push(bytes);
        }
    }
    let prompt = join_prompt(&photo.prefix_tags, &tags.scene);
    let character_prompts = prompted.iter().map(|c| c.tags.trim().to_string()).collect();
    Ok(GenerateImageRequest {
        prompt,
        character_prompts,
        character_references: references,
        ..Default::default()
    })
}

async fn codex_request(description: &str, subjects: &[PhotoSubject]) -> Result<GenerateImageRequest> {
    let portraits: Vec<_> = subjects
        .iter()
        .filter_map(|subject| portrait_path(subject).ok().map(|path| (subject, path)))
        .take(CODEX_MAX_REFERENCES)
        .collect();
    if portraits.is_empty() {
        return Ok(GenerateImageRequest {
            prompt: description.to_string(),
            ..Default::default()
        });
    }
    let byte_budget = CODEX_MAX_REFERENCE_BYTES / portraits.len();
    let mut references = Vec::with_capacity(portraits.len());
    let mut assignments = String::new();
    for (index, (subject, path)) in portraits.into_iter().enumerate() {
        let bytes = tokio::fs::read(path)
            .await
            .with_context(|| format!("读取 {} 的参考立绘失败", subject.name))?;
        let image = tokio::task::spawn_blocking(move || {
            image_generation::prepare_codex_portrait(&bytes, byte_budget)
        })
        .await?
        .with_context(|| format!("处理 {} 的参考立绘失败", subject.name))?;
        references.push(image);
        assignments.push_str(&format!("参考图 {} 对应「{}」。\n", index + 1, subject.name));
    }
    let prompt = format!("{assignments}\n{CODEX_PORTRAIT_PROMPT}\n\n画面描述\n{description}");
    Ok(GenerateImageRequest {
        prompt,
        character_references: references,
        ..Default::default()
    })
}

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
    let photo = library.photography;
    let (mut request, album_prompt) = match (prompt_format(&settings)?, prompt) {
        (PhotoPromptFormat::Tags, PhotoPrompt::Tags(tags)) => {
            settings.novelai.width = photo.width;
            settings.novelai.height = photo.height;
            let request = novelai_request(&photo, tags, subjects).await?;
            let album_prompt = tags.describe(&request.prompt);
            (request, album_prompt)
        }
        (PhotoPromptFormat::Description, PhotoPrompt::Description { description }) => {
            let description = description.trim();
            ensure!(!description.is_empty(), "请先构图或填写画面描述");
            let request = if settings.provider == "codex" && photo.use_codex_references {
                codex_request(description, subjects).await?
            } else {
                GenerateImageRequest {
                    prompt: description.to_string(),
                    ..Default::default()
                }
            };
            (request, description.to_string())
        }
        _ => bail!("请重新构图或填写当前生图供应商所需的提示词"),
    };
    if settings.provider == "codex" {
        photo.codex.validate(&settings.model)?;
        if let Some(timeout) = photo.codex.timeout_secs {
            settings.timeout_secs = timeout;
        }
        request.codex_photography = Some(photo.codex);
        tracing::info!(
            "[摄影] Codex 拍摄：入镜 {} 人，附立绘 {} 张",
            subjects.len(),
            request.character_references.len()
        );
    }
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
