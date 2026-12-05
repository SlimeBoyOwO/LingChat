//! 识图能力：图片交给谁看（原生直发对话模型 / 视觉模型转述）、视觉模型转述调用、
//! 场景背景的室内外判断。模型取「视觉模型」角色，缺省跟随对话模型。

use std::time::Instant;

use anyhow::{Result, anyhow};
use tauri::AppHandle;

use crate::ai_service::game_system::scene_store::LocationType;
use crate::ai_service::llm::provider_config::{
    native_vision_enabled, resolve_chat_provider, resolve_vision_provider,
};
use crate::ai_service::llm::vision::{self, VisionTarget};
use crate::ai_service::llm::{LlmSlot, slot_snapshot};
use crate::ai_service::types::LlmMessage;
use crate::utils::image::{image_bytes_to_native_data_url, sniff_image_mime};

/// 转述的输出上限（token）。
const NARRATE_MAX_TOKENS: u32 = 4096;
/// 视觉请求的 HTTP 读超时（视频体积大，统一按较宽的值）。
pub(super) const MEDIA_HTTP_TIMEOUT_SECS: u64 = 210;

fn auto_compress_image(app: &AppHandle) -> bool {
    crate::config::app_config::AppConfig::load(app)
        .map(|c| c.auto_compress_image)
        .unwrap_or(true)
}

#[derive(Clone, Copy)]
pub enum VisualMedia {
    Image,
    Video,
}

/// 一次转述的结果。
pub struct Narration {
    pub text: String,
    pub model: String,
}

/// 视觉模型转述一张图或一段视频；未配置视觉模型时返回错误。
pub async fn narrate(
    app: &AppHandle,
    media: VisualMedia,
    bytes: &[u8],
    mime: &str,
    prompt: &str,
    max_tokens: u32,
) -> Result<Narration> {
    let provider = resolve_vision_provider(app)
        .filter(|p| !p.model.is_empty())
        .ok_or_else(|| anyhow!("未配置视觉模型"))?;
    let http = crate::ai_service::llm::factory::build_http_client(MEDIA_HTTP_TIMEOUT_SECS)?;
    let target = VisionTarget::from_provider(&provider, MEDIA_HTTP_TIMEOUT_SECS);
    let model = target.model().to_string();

    tracing::info!("[Vision] 交给视觉模型（{model}）转述...");
    let started = Instant::now();
    let result = match media {
        VisualMedia::Image => {
            vision::analyze_image(
                &http,
                &target,
                prompt,
                bytes,
                mime,
                max_tokens,
                auto_compress_image(app),
            )
            .await
        },
        VisualMedia::Video => {
            vision::analyze_video(&http, &target, prompt, bytes, mime, max_tokens).await
        },
    }?;
    tracing::info!(
        "[Vision] 转述完成：{:.2}s，输入 {:?} / 输出 {:?} token",
        started.elapsed().as_secs_f64(),
        result.input_tokens,
        result.output_tokens
    );
    Ok(Narration {
        text: result.text,
        model,
    })
}

/// 一张图的处理意图。调用方只说明手里是什么图，给谁看由 [`deliver_image`] 决定。
#[derive(Clone, Copy)]
pub enum ImageIntent<'a> {
    /// 聊天里附带的截图，连同玩家这句话一起理解
    ChatScreenshot {
        user_name: &'a str,
        user_text: &'a str,
    },
    /// 拖拽投喂的单张图片
    DroppedFile { user_name: &'a str },
    /// 主动窥屏的桌面截图：两种投递方式都要给出一句完整 prompt
    PeekDesktop {
        ai_name: &'a str,
        user_name: &'a str,
    },
}

/// 一次识图或听音投递的结果。
#[derive(Default)]
pub struct MediaDelivery {
    /// 原生直发：挂进本轮请求的 data URL（不写记忆）；转述时为 None
    pub attach: Option<String>,
    /// 落进上下文的文本：转述是内容描述，原生时是与意图配套的那句话
    pub text: Option<String>,
}

/// 意图在两种投递方式下各自的文本。
#[derive(Default)]
struct IntentPlan {
    /// 原生直发时要一并落进上下文的轻提示；None 表示不需要额外台词
    native_hint: Option<String>,
    /// 转述用的识图 prompt
    describe_prompt: String,
    /// 转述结果的前后包装（窥屏要嵌进一句整话里）
    describe_prefix: String,
    describe_suffix: String,
}

impl ImageIntent<'_> {
    fn label(&self) -> &'static str {
        match self {
            Self::ChatScreenshot { .. } => "聊天截图",
            Self::DroppedFile { .. } => "图片投喂",
            Self::PeekDesktop { .. } => "主动窥屏",
        }
    }

    fn plan(&self) -> IntentPlan {
        match *self {
            Self::ChatScreenshot {
                user_name,
                user_text,
            } => IntentPlan {
                native_hint: None,
                describe_prompt: format!(
                    "你是一个图像信息转述者，你将饰演旁白这一角色输出台词，用第三人称叙述把你看到的画面描述给其他AI让他理解用户的图片内容。用户（名字是\"{user_name}\"）的信息是：\"{user_text}\"\n\n以上是用户发的消息，请切合用户实际获取信息的需要，获取画面中的重点内容，用200字描述主体部分即可。如果你看到一个聊天窗口，有角色的立绘和对话框，不要描述这部分，只描述桌面上的其他内容。因为那部分是玩家与AI的聊天窗口。但如果用户信息中明确提到了AI的立绘，背景等（比如用户消息说“看看你的周围，这是哪里呀？”）的时候，你可以描述AI的立绘或背景来告诉主AI的环境感知能力。"
                ),
                ..Default::default()
            },
            Self::DroppedFile { user_name } => IntentPlan {
                native_hint: Some(format!(
                    "用户（名字是\"{user_name}\"）发来一张图片，请你直接查看图片内容。"
                )),
                describe_prompt: format!(
                    "用户（名字是\"{user_name}\"）给你看了一张图片，请你用第三人称叙述把你看到的画面描述给其他AI让他理解用户的图片内容"
                ),
                ..Default::default()
            },
            Self::PeekDesktop { ai_name, user_name } => IntentPlan {
                native_hint: Some(format!(
                    "{{ {ai_name} 偷看了一眼 {user_name} 的电脑桌面，请你结合桌面截图内容与 {user_name} 自然地聊两句。 }}"
                )),
                describe_prompt: "你是一个图像信息转述者，你将需要把你看到的画面描述给另一个AI让他理解用户的图片内容。用户开放了那个AI的自主窥屏功能，请获取桌面画面中的重点内容，用200字描述主体部分即可。如果你看到一个聊天窗口，有角色的立绘和对话框，不要描述这部分，只描述桌面上的其他内容。因为那部分是玩家与AI的聊天窗口。".to_string(),
                describe_prefix: format!("{{ {ai_name} 偷看了一眼 {user_name} 的电脑桌面: "),
                describe_suffix: " }".to_string(),
            },
        }
    }
}

/// 图片交给谁看：对话模型开了原生识图就当轮直发，否则先让视觉模型转成文本。
/// 调用方拿到结果自己决定落哪（当轮请求 / 台词表）。转述失败时两项都为 None，
/// 调用方按各自策略降级。
pub async fn deliver_image(
    app: &AppHandle,
    image_bytes: &[u8],
    intent: ImageIntent<'_>,
) -> MediaDelivery {
    let plan = intent.plan();

    if native_vision_enabled(app) {
        let compress = resolve_chat_provider(app)
            .map(|p| p.native_image_compress())
            .unwrap_or_default();
        if let Some(attach) =
            image_bytes_to_native_data_url(image_bytes, compress, auto_compress_image(app))
        {
            tracing::info!(
                "[Vision] {} 走原生识图：图片当轮直发对话模型（不写记忆）。",
                intent.label()
            );
            return MediaDelivery {
                attach: Some(attach),
                text: plan.native_hint,
            };
        }
        tracing::warn!("[Vision] {} 图片编码失败，回退到旁白转述。", intent.label());
    }

    match narrate(
        app,
        VisualMedia::Image,
        image_bytes,
        sniff_image_mime(image_bytes),
        &plan.describe_prompt,
        NARRATE_MAX_TOKENS,
    )
    .await
    {
        Ok(narration) => MediaDelivery {
            attach: None,
            text: Some(format!(
                "{}{}{}",
                plan.describe_prefix, narration.text, plan.describe_suffix
            )),
        },
        Err(e) => {
            tracing::error!("[Vision] {} 转述失败: {e:#}", intent.label());
            MediaDelivery::default()
        },
    }
}

/// 描述生成的输出上限（token）。
const DESCRIBE_MAX_TOKENS: u32 = 1024;

/// 看服装立绘生成一段服装描述，供 AI 换装时参考。
pub async fn describe_costume(
    app: &AppHandle,
    image_bytes: &[u8],
    character_name: &str,
    costume_name: &str,
) -> Result<String> {
    let costume = if costume_name.is_empty() || costume_name == "default" {
        "日常服装".to_string()
    } else {
        format!("「{costume_name}」")
    };
    let prompt = format!(
        "图片是角色「{character_name}」穿着{costume}的立绘。请用中文写一段服装描述，供其他AI判断这身打扮适合什么场合。\
         以「{character_name}换上了…」开头，从头到脚依次写出发饰、配饰、上衣、下装、鞋袜等可见细节，包括颜色和穿法。\
         不要描述表情、姿势和背景，不要评价，只输出描述本身，120字以内。\n\
         示例：钦灵换上了自己的日常服装，头上戴着淡蓝色的墨镜，穿着松垮的，半开着的蓝绿色卫衣，里面穿着白色衬衫，不穿裤子，休闲的运动鞋里穿着白色短袜。"
    );
    let narration = narrate(
        app,
        VisualMedia::Image,
        image_bytes,
        sniff_image_mime(image_bytes),
        &prompt,
        DESCRIBE_MAX_TOKENS,
    )
    .await?;
    Ok(narration.text.trim().to_string())
}

/// 看场景背景图生成一段场景描述（末尾标明室内或室外），供 AI 选择场景时参考。
pub async fn describe_scene(
    app: &AppHandle,
    image_bytes: &[u8],
    scene_name: &str,
) -> Result<String> {
    let prompt = format!(
        "图片是场景「{scene_name}」的背景图。请用中文写一段场景描述，供其他AI判断什么时候切换到这里。\
         以「这里是…」开头，写出这是什么地方、显眼的物件与氛围，最后单独用「室内。」或「室外。」结尾标明室内外。\
         不要评价画风，只输出描述本身，120字以内。\n\
         示例：这里是风雪的占卜摊，里面有风雪的水晶球，天文望远镜以及具有魔法气息的药水瓶。外面有很多可爱的星星。室内。"
    );
    let narration = narrate(
        app,
        VisualMedia::Image,
        image_bytes,
        sniff_image_mime(image_bytes),
        &prompt,
        DESCRIBE_MAX_TOKENS,
    )
    .await?;
    Ok(narration.text.trim().to_string())
}

/// 判断场景是室内还是室外：有背景图时先交给视觉模型看图，未配置或失败时回退
/// 对话模型按名称与描述纯文本判断。输出无法解析或都失败时返回 None。
pub async fn classify_scene_location(
    app: &AppHandle,
    chat_llm: &LlmSlot,
    image: Option<&[u8]>,
    name: &str,
    desc: &str,
) -> Option<LocationType> {
    if let Some(image_bytes) = image {
        let prompt = format!(
            "你是场景分类助手。根据场景名称、描述和背景图判断该地点是室内还是室外。\
             只输出三个词之一：室内、室外、不确定\n场景名：{name}\n描述：{desc}"
        );
        match narrate(
            app,
            VisualMedia::Image,
            image_bytes,
            sniff_image_mime(image_bytes),
            &prompt,
            NARRATE_MAX_TOKENS,
        )
        .await
        {
            Ok(narration) => match parse_location_answer(&narration.text) {
                Some(location) => return Some(location),
                None => tracing::info!("[SceneLocation] 视觉标注输出无法解析：{}", narration.text),
            },
            Err(e) => tracing::info!("[SceneLocation] 视觉标注不可用，回退纯文本判断: {e:#}"),
        }
    }

    let llm = slot_snapshot(chat_llm).await?;
    if !llm.config().is_usable() {
        return None;
    }
    let msgs = vec![
        LlmMessage::system(
            "你是场景分类助手。根据场景名称和描述判断该地点是室内还是室外。\
             只输出三个词之一：室内、室外、不确定",
        ),
        LlmMessage::user(format!("场景名：{name}\n描述：{desc}")),
    ];
    let answer = match llm.complete(&msgs).await {
        Ok(text) => text.trim().to_string(),
        Err(e) => {
            tracing::warn!("[SceneLocation] 场景「{name}」室内外标注失败: {e}");
            return None;
        },
    };
    let location = parse_location_answer(&answer);
    if location.is_none() {
        tracing::info!("[SceneLocation] 场景「{name}」标注输出无法解析：{answer}");
    }
    location
}

/// 解析标注输出：「不确定/未知」→ Unknown，其次室外，再次室内。
fn parse_location_answer(answer: &str) -> Option<LocationType> {
    if answer.contains("不确定") || answer.contains("未知") {
        Some(LocationType::Unknown)
    } else if answer.contains("室外") {
        Some(LocationType::Outdoor)
    } else if answer.contains("室内") {
        Some(LocationType::Indoor)
    } else {
        None
    }
}
