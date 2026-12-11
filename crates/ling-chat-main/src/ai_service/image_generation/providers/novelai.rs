//! NovelAI 图片协议与官方前端模型发现；不维护模型编号列表。

use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use base64::Engine;
use futures_util::{StreamExt, stream};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::catalog::{cache_key, cached_catalog};
use super::super::http::{MAX_RESPONSE_BYTES, limited_body, validate_base_url, validate_url};
use super::super::provider::{ImageModelCatalog, ImagePromptHints, ImageProvider};
use super::super::{GenerateImageRequest, ImageGenerationSettings};

const API_BASE: &str = "https://image.novelai.net";
const FRONTEND: &str = "https://novelai.net/image";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NovelAiSettings {
    pub api_key: String,
    pub base_url: String,
    pub models_url: String,
    pub frontend_url: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub scale: f64,
    pub sampler: String,
    pub seed: Option<u32>,
    pub negative_prompt: String,
    pub strength: f64,
    pub noise: f64,
    pub transport: String,
    pub parameters_json: String,
    pub reference_type: String,
    pub reference_strength: f64,
    pub reference_fidelity: f64,
    pub cfg_rescale: f64,
    pub skip_cfg_above_sigma: Option<f64>,
    pub noise_schedule: String,
    pub sm: bool,
    pub sm_dyn: bool,
}

const DEFAULT_NEGATIVE_PROMPT: &str = "lowres, artistic error, film grain, scan artifacts, worst quality, bad quality, jpeg artifacts, very displeasing, chromatic aberration, multiple views, logo, too many watermarks, negative space, blank page, bad anatomy, bad hands, extra limbs, extra arms, extra legs, malformed limbs, watermark, signature, text, username";

impl Default for NovelAiSettings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            base_url: String::new(),
            models_url: String::new(),
            frontend_url: String::new(),
            width: 1024,
            height: 1024,
            steps: 28,
            scale: 5.0,
            sampler: "k_euler_ancestral".into(),
            seed: None,
            negative_prompt: DEFAULT_NEGATIVE_PROMPT.into(),
            strength: 0.7,
            noise: 0.0,
            transport: "auto".into(),
            parameters_json: "{}".into(),
            reference_type: "character&style".into(),
            reference_strength: 1.0,
            reference_fidelity: 1.0,
            cfg_rescale: 0.0,
            skip_cfg_above_sigma: None,
            noise_schedule: String::new(),
            sm: false,
            sm_dyn: false,
        }
    }
}

impl NovelAiSettings {
    pub fn normalize(&mut self) {
        self.api_key = self.api_key.trim().into();
        self.base_url = self.base_url.trim().trim_end_matches('/').into();
        self.models_url = self.models_url.trim().into();
        self.frontend_url = self.frontend_url.trim().into();
        self.sampler = self.sampler.trim().into();
        self.transport = self.transport.trim().into();
        self.reference_type = self.reference_type.trim().into();
        self.noise_schedule = self.noise_schedule.trim().into();
        if self.reference_type.is_empty() {
            self.reference_type = "character&style".into();
        }
        if self.parameters_json.trim().is_empty() {
            self.parameters_json = "{}".into();
        }
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.width >= 64
                && self.height >= 64
                && self.width <= 4096
                && self.height <= 4096
                && self.width % 64 == 0
                && self.height % 64 == 0,
            "NovelAI 宽高须为 64 的倍数，范围 64–4096"
        );
        ensure!((1..=100).contains(&self.steps), "NovelAI 步数须为 1–100");
        ensure!(
            self.scale.is_finite() && self.scale > 0.0 && self.scale <= 100.0,
            "NovelAI 提示词引导值无效"
        );
        ensure!(
            self.strength.is_finite()
                && (0.0..=1.0).contains(&self.strength)
                && self.noise.is_finite()
                && (0.0..=1.0).contains(&self.noise),
            "NovelAI 参考图强度或噪声须为 0–1"
        );
        ensure!(
            matches!(self.transport.as_str(), "auto" | "json" | "sse"),
            "NovelAI 传输方式无效"
        );
        ensure!(
            matches!(
                self.reference_type.as_str(),
                "character&style" | "character"
            ),
            "NovelAI 角色参考类型无效"
        );
        ensure!(
            self.reference_strength.is_finite()
                && (0.0..=5.0).contains(&self.reference_strength)
                && self.reference_fidelity.is_finite()
                && (0.0..=1.0).contains(&self.reference_fidelity),
            "NovelAI 角色参考强度须为 0–5，保真度须为 0–1"
        );
        ensure!(
            self.cfg_rescale.is_finite() && (0.0..=1.0).contains(&self.cfg_rescale),
            "NovelAI 引导重缩放须为 0–1"
        );
        ensure!(
            self.skip_cfg_above_sigma
                .is_none_or(|v| v.is_finite() && v > 0.0 && v <= 100.0),
            "NovelAI CFG 延迟 sigma 须为大于 0 且不超过 100"
        );
        ensure!(
            self.noise_schedule.is_empty()
                || matches!(
                    self.noise_schedule.as_str(),
                    "native" | "karras" | "exponential" | "polyexponential"
                ),
            "NovelAI 噪声调度无效"
        );
        ensure!(!self.sm_dyn || self.sm, "NovelAI SMEA DYN 须先启用 SMEA");
        let extra: Value =
            serde_json::from_str(&self.parameters_json).context("NovelAI 附加参数不是有效 JSON")?;
        ensure!(extra.is_object(), "NovelAI 附加参数必须为 JSON 对象");
        ensure!(
            extra.get("n_samples").is_none_or(|v| v.as_u64() == Some(1)),
            "当前生图功能每次只生成一张图片"
        );
        Ok(())
    }

    fn base(&self) -> &str {
        if self.base_url.is_empty() {
            API_BASE
        } else {
            &self.base_url
        }
    }
}

#[derive(Clone, Default, Serialize)]
pub struct NovelAiMetadata {
    pub parameters_version: Option<u32>,
    pub streaming_models: Vec<String>,
}

pub struct NovelAiProvider {
    settings: NovelAiSettings,
}

impl NovelAiProvider {
    pub fn new(settings: &ImageGenerationSettings) -> Self {
        Self {
            settings: settings.novelai.clone(),
        }
    }
}

#[async_trait]
impl ImageProvider for NovelAiProvider {
    fn validate(&self) -> Result<()> {
        self.settings.validate()
    }

    fn prompt_hints(&self) -> ImagePromptHints {
        ImagePromptHints {
            description: "使用当前 NovelAI 生图模型生成图片并加入背景/场景库。prompt 主要使用英文逗号分隔的正向 tags，按主体、外观、衣着、构图、背景和风格描述，重要内容靠前；可用 negative_prompt 提供不希望出现的负向 tags（Undesired Content）。保留用户给出的 tags 与权重语法。不要把说明性长文直接当作 tags。不能在参数中改写凭据、端点或模型。仅当用户要求切换背景时设置 apply_background。",
            prompt: "英文逗号分隔的正向 tags；主体和重要特征靠前，可保留权重语法",
            negative_prompt: Some(
                "英文逗号分隔的负向 tags（Undesired Content）；仅覆盖本次调用。省略则使用配置中的负向 tags，空字符串表示本次清空。",
            ),
        }
    }

    async fn list_models(&self, http: &Client, refresh: bool) -> Result<ImageModelCatalog> {
        list_models(http, &self.settings, refresh).await
    }

    async fn generate(
        &self,
        http: &Client,
        model: &str,
        request: &GenerateImageRequest,
        reference: Option<&[u8]>,
    ) -> Result<String> {
        let mut settings = self.settings.clone();
        // 单次覆盖只作用于适配器的配置副本。
        if let Some(negative) = request.negative_prompt.as_deref() {
            settings.negative_prompt = negative.trim().into();
        }
        if let Some(parameters) = &request.parameters {
            if let Some(width) = parameters.width {
                settings.width = width;
            }
            if let Some(height) = parameters.height {
                settings.height = height;
            }
            if let Some(steps) = parameters.steps {
                settings.steps = steps;
            }
            if let Some(scale) = parameters.scale {
                settings.scale = scale;
            }
            if let Some(sampler) = parameters.sampler.as_deref()
                && !sampler.trim().is_empty()
            {
                settings.sampler = sampler.trim().into();
            }
            if let Some(seed) = parameters.seed {
                settings.seed = Some(seed);
            }
            if let Some(cfg_rescale) = parameters.cfg_rescale {
                settings.cfg_rescale = cfg_rescale;
            }
            if let Some(sigma) = parameters.skip_cfg_above_sigma {
                settings.skip_cfg_above_sigma = Some(sigma);
            }
            if let Some(schedule) = parameters.noise_schedule.as_deref()
                && !schedule.trim().is_empty()
            {
                settings.noise_schedule = schedule.trim().into();
            }
            if let Some(sm) = parameters.sm {
                settings.sm = sm;
            }
            if let Some(sm_dyn) = parameters.sm_dyn {
                settings.sm_dyn = sm_dyn;
            }
            if let Some(strength) = parameters.strength {
                settings.strength = strength;
            }
            if let Some(noise) = parameters.noise {
                settings.noise = noise;
            }
        }
        settings.validate()?;
        generate(
            http,
            &settings,
            model,
            request.prompt.trim(),
            reference,
            &request.character_references,
            &request.character_prompts,
        )
        .await
    }
}

async fn list_models(
    http: &Client,
    settings: &NovelAiSettings,
    refresh: bool,
) -> Result<ImageModelCatalog> {
    let page = if settings.frontend_url.is_empty() {
        FRONTEND
    } else {
        &settings.frontend_url
    };
    let source = if settings.models_url.is_empty() {
        page
    } else {
        &settings.models_url
    };
    validate_url(source)?;
    let key = cache_key(
        &format!("novelai:{}", settings.base()),
        source,
        &settings.api_key,
    );
    cached_catalog(key, refresh, || async {
        tokio::time::timeout(Duration::from_secs(45), async {
            if settings.models_url.is_empty() {
                discover_frontend(http, page).await
            } else {
                let mut request = http.get(source);
                if validate_url(source)?.origin() == validate_url(settings.base())?.origin()
                    && !settings.api_key.is_empty()
                {
                    request = request.bearer_auth(&settings.api_key);
                }
                let response = request
                    .timeout(Duration::from_secs(15))
                    .send()
                    .await?
                    .error_for_status()?;
                let payload: Value =
                    serde_json::from_slice(&limited_body(response, 4 * 1024 * 1024).await?)?;
                let entries = payload
                    .get("data")
                    .or_else(|| payload.get("models"))
                    .and_then(Value::as_array)
                    .context("自定义 NovelAI 模型目录缺少 data/models 数组")?;
                let mut models = Vec::new();
                for entry in entries {
                    if let Some(id) = entry
                        .as_str()
                        .or_else(|| entry.get("id").and_then(Value::as_str))
                    {
                        if !id.trim().is_empty() && !models.iter().any(|s| s == id) {
                            models.push(id.to_string());
                        }
                    }
                }
                ensure!(!models.is_empty(), "自定义 NovelAI 目录没有返回模型");
                Ok(ImageModelCatalog {
                    models,
                    source: source.into(),
                    warning: String::new(),
                    allow_automatic: true,
                    novelai_metadata: Some(NovelAiMetadata {
                        parameters_version: payload
                            .get("parameters_version")
                            .and_then(Value::as_u64)
                            .and_then(|v| v.try_into().ok()),
                        streaming_models: payload
                            .get("streaming_models")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    }),
                })
            }
        })
        .await
        .context("NovelAI 模型发现超时，可手动填写模型编号")?
    })
    .await
}

async fn discover_frontend(http: &reqwest::Client, page: &str) -> Result<ImageModelCatalog> {
    let response = http
        .get(page)
        .timeout(Duration::from_secs(15))
        .send()
        .await?
        .error_for_status()?;
    let html = String::from_utf8(limited_body(response, 4 * 1024 * 1024).await?)?;
    let base = validate_url(page)?;
    let script_pattern = Regex::new(r#"<script\b[^>]*\bsrc=["']([^"']+)["']"#)?;
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for matched in script_pattern.captures_iter(&html) {
        let Ok(url) = base.join(&matched[1]) else {
            continue;
        };
        if url.origin() == base.origin()
            && url.path().ends_with(".js")
            && seen.insert(url.to_string())
        {
            urls.push(url);
        }
        if urls.len() >= 80 {
            break;
        }
    }
    let mut requests = stream::iter(urls)
        .map(|url| {
            let http = http.clone();
            async move {
                let response = http
                    .get(url)
                    .timeout(Duration::from_secs(15))
                    .send()
                    .await?
                    .error_for_status()?;
                let bytes = limited_body(response, 4 * 1024 * 1024).await?;
                Ok::<_, anyhow::Error>(String::from_utf8(bytes)?)
            }
        })
        .buffer_unordered(6);
    let mut bytes = 0usize;
    while let Some(response) = requests.next().await {
        let Ok(script) = response else { continue };
        bytes += script.len();
        ensure!(bytes <= 24 * 1024 * 1024, "NovelAI 网页模型发现数据量超限");
        if let Ok((models, metadata)) = parse_frontend_models(&script) {
            return Ok(ImageModelCatalog {
                models,
                source: page.into(),
                allow_automatic: true,
                warning: "来自官方当前网页模型定义，实际可用性以账号及生成接口回执为准".into(),
                novelai_metadata: Some(metadata),
            });
        }
    }
    anyhow::bail!(
        "官方网页未返回可解析的图片模型定义；请刷新或手动填写模型编号，没有使用内置模型名单"
    )
}

fn parse_frontend_models(script: &str) -> Result<(Vec<String>, NovelAiMetadata)> {
    let enums = Regex::new(r#"\(\(([A-Za-z_$][\w$]*)=\{\}\)"#)?;
    let entries = Regex::new(r#"\.([\w$]+)\s*=\s*["']([a-zA-Z][a-zA-Z0-9._-]*)["']"#)?;
    let mut models = Vec::new();
    for start in enums.captures_iter(script) {
        let from = start.get(0).unwrap().end();
        let end = script[from..]
            .find(&format!(",{})", &start[1]))
            .map(|n| from + n);
        let Some(end) = end.filter(|end| end - from < 64 * 1024) else {
            continue;
        };
        let block = &script[from..end];
        if !block.contains("nai-diffusion") {
            continue;
        }
        models = entries
            .captures_iter(block)
            .filter(|c| {
                let key = c[1].to_lowercase();
                !key.contains("custom")
                    && !key.contains("test")
                    && !key.contains("unknown")
                    && !c[2].contains("inpainting")
            })
            .map(|c| c[2].to_string())
            .collect();
        if !models.is_empty() {
            break;
        }
    }
    ensure!(!models.is_empty(), "没有图片模型枚举");
    // 网页同时导出别名的双向转换，只排除扩展了 API 编号的显示别名。
    // 反向转换（API 编号 -> 显示别名）不能用于隐藏实际可调用的模型。
    let aliases = Regex::new(r#"return["']([^"']+)["']===\w+\?["']([^"']+)["']:void 0"#)?;
    let hidden: HashSet<_> = aliases
        .captures_iter(script)
        .filter(|c| c[1].starts_with(&format!("{}-", &c[2])) && models.iter().any(|id| id == &c[2]))
        .map(|c| c[1].to_string())
        .collect();
    models.retain(|id| !hidden.contains(id));
    let numbers = Regex::new(r"\d+")?;
    // 同版本内 full（高 Effort）排最前，自动选择据此落到 full；局部重绘版本排最后。
    models.sort_by_key(|id| {
        let variant = if id.ends_with("-full") {
            0
        } else if id.contains("inpainting") {
            2
        } else {
            1
        };
        (
            std::cmp::Reverse(
                numbers
                    .find_iter(id)
                    .filter_map(|m| m.as_str().parse::<u32>().ok())
                    .collect::<Vec<_>>(),
            ),
            variant,
        )
    });
    let mut seen = HashSet::new();
    models.retain(|id| seen.insert(id.clone()));
    let versions = Regex::new(r"params_version\s*[:=]\s*(\d+)")?;
    let parameters_version = versions
        .captures_iter(script)
        .filter_map(|m| m[1].parse::<u32>().ok())
        .filter(|v| *v > 0 && *v <= 100)
        .max();
    let cases = Regex::new(r#"((?:case["'][^"']+["']:)+)return\{([^{}]*)\}"#)?;
    let labels = Regex::new(r#"case["']([^"']+)["']:"#)?;
    let streaming = Regex::new(r"streamedResponses\s*:\s*(?:!0|true)")?;
    let mut streaming_models = Vec::new();
    for body in cases.captures_iter(script) {
        if streaming.is_match(&body[2]) {
            streaming_models.extend(
                labels
                    .captures_iter(&body[1])
                    .map(|c| c[1].to_string())
                    .filter(|id| models.contains(id)),
            );
        }
    }
    Ok((
        models,
        NovelAiMetadata {
            parameters_version,
            streaming_models,
        },
    ))
}

/// 第 index 个角色的横向中心：均匀排开后吸附到官方 5×5 网格（0.1 ~ 0.9）。
fn character_x(index: usize, count: usize) -> f64 {
    let x = (index as f64 + 0.5) / count.max(1) as f64;
    let cell = ((x - 0.1) / 0.2).round().clamp(0.0, 4.0);
    (cell * 2.0 + 1.0) / 10.0
}

fn payload(
    settings: &NovelAiSettings,
    model: &str,
    prompt: &str,
    reference: Option<&[u8]>,
    characters: &[Vec<u8>],
    character_prompts: &[String],
    metadata: Option<&NovelAiMetadata>,
) -> Result<(Value, bool)> {
    settings.validate()?;
    let streaming = match settings.transport.as_str() {
        "sse" => true,
        "json" => false,
        _ => metadata.is_some_and(|m| m.streaming_models.iter().any(|id| id == model)),
    };
    let mut parameters = json!({
        "params_version": metadata.and_then(|m| m.parameters_version).unwrap_or(4),
        "width": settings.width, "height": settings.height, "steps": settings.steps,
        "scale": settings.scale, "sampler": settings.sampler, "seed": settings.seed.unwrap_or_else(rand::random),
        "n_samples": 1, "negative_prompt": settings.negative_prompt,
        "v4_prompt": {"caption":{"base_caption": prompt, "char_captions":[]}, "use_coords":false, "use_order":true},
        "v4_negative_prompt": {"caption":{"base_caption":settings.negative_prompt, "char_captions":[]}, "legacy_uc":false}
    });
    // 与官方前端一致：角色提示词写进 char_captions，负向按同样条数补空。
    // 单人位置交给模型；多人按顺序从左到右排开并开启坐标，避免人物叠在画面中央。
    let mut input = prompt.to_string();
    if !character_prompts.is_empty() {
        if model.starts_with("nai-diffusion-4") || model.starts_with("nai-diffusion-5") {
            let limit = if model.starts_with("nai-diffusion-5") {
                32
            } else {
                6
            };
            let prompts = &character_prompts[..character_prompts.len().min(limit)];
            let count = prompts.len();
            let centers: Vec<Value> = (0..count)
                .map(|i| json!({"x": character_x(i, count), "y": 0.5}))
                .collect();
            parameters["v4_prompt"]["use_coords"] = json!(count > 1);
            parameters["v4_prompt"]["caption"]["char_captions"] = json!(
                prompts
                    .iter()
                    .zip(&centers)
                    .map(|(p, c)| json!({"char_caption": p, "centers": [c]}))
                    .collect::<Vec<_>>()
            );
            parameters["v4_negative_prompt"]["caption"]["char_captions"] = json!(
                centers
                    .iter()
                    .map(|c| json!({"char_caption": "", "centers": [c]}))
                    .collect::<Vec<_>>()
            );
            parameters["characterPrompts"] = json!(
                prompts
                    .iter()
                    .zip(&centers)
                    .map(|(p, c)| json!({"prompt": p, "uc": "", "center": c, "enabled": true}))
                    .collect::<Vec<_>>()
            );
        } else {
            input = format!("{prompt}, {}", character_prompts.join(", "));
            parameters["v4_prompt"]["caption"]["base_caption"] = json!(input);
        }
    }
    if !characters.is_empty() {
        let count = characters.len();
        let engine = base64::engine::general_purpose::STANDARD;
        parameters["director_reference_images"] = json!(
            characters
                .iter()
                .map(|c| engine.encode(c))
                .collect::<Vec<_>>()
        );
        parameters["director_reference_descriptions"] = json!(vec![
            json!({"caption":{"base_caption": settings.reference_type, "char_captions":[]}, "legacy_uc":false});
            count
        ]);
        parameters["director_reference_information_extracted"] = json!(vec![1; count]);
        parameters["director_reference_strength_values"] =
            json!(vec![settings.reference_strength; count]);
        // 官方前端以 1 - 保真度 发送次级强度；只有 V4.5 有保真度，其余模型固定为 1。
        let fidelity = if model.starts_with("nai-diffusion-4-5") {
            settings.reference_fidelity
        } else {
            1.0
        };
        parameters["director_reference_secondary_strength_values"] =
            json!(vec![1.0 - fidelity; count]);
    }
    // 与官方前端一致：引导重缩放与噪声调度仅在启用时发送；V5 固定 karras。
    if settings.cfg_rescale > 0.0 {
        parameters["cfg_rescale"] = json!(settings.cfg_rescale);
    }
    if let Some(sigma) = settings.skip_cfg_above_sigma
        && !model.starts_with("nai-diffusion-5")
    {
        parameters["skip_cfg_above_sigma"] = json!(sigma);
    }
    if model.starts_with("nai-diffusion-5") {
        parameters["noise_schedule"] = json!("karras");
    } else if !settings.noise_schedule.is_empty() {
        parameters["noise_schedule"] = json!(settings.noise_schedule);
    }
    // SMEA 仅旧模型支持；img2img 与官方一致强制关闭，DYN 依赖 SMEA。
    if reference.is_none()
        && settings.sm
        && !model.starts_with("nai-diffusion-4")
        && !model.starts_with("nai-diffusion-5")
    {
        parameters["sm"] = json!(true);
        parameters["sm_dyn"] = json!(settings.sm_dyn);
    }
    for (key, value) in serde_json::from_str::<Value>(&settings.parameters_json)?
        .as_object()
        .unwrap()
    {
        parameters[key] = value.clone();
    }
    parameters["n_samples"] = json!(1);
    let action = if let Some(image) = reference {
        parameters["image"] = json!(base64::engine::general_purpose::STANDARD.encode(image));
        parameters["strength"] = json!(settings.strength);
        parameters["noise"] = json!(settings.noise);
        "img2img"
    } else {
        "generate"
    };
    if streaming {
        parameters["stream"] = json!("sse");
    }
    Ok((
        json!({"input":input, "model":model, "action":action, "parameters":parameters}),
        streaming,
    ))
}

async fn generate(
    http: &Client,
    settings: &NovelAiSettings,
    model: &str,
    prompt: &str,
    reference: Option<&[u8]>,
    characters: &[Vec<u8>],
    character_prompts: &[String],
) -> Result<String> {
    ensure!(
        !settings.api_key.is_empty(),
        "请填写 NovelAI Persistent API Token"
    );
    validate_base_url(settings.base())?;
    let characters = characters.to_vec();
    let padded = model.starts_with("nai-diffusion-4-5");
    let characters = tokio::task::spawn_blocking(move || {
        characters
            .iter()
            .map(|c| {
                if padded {
                    pad_character_reference(c)
                } else {
                    bucket_character_reference(c)
                }
            })
            .collect::<Result<Vec<_>>>()
    })
    .await
    .context("处理 NovelAI 角色参考图失败")??;
    let catalog = list_models(http, settings, false).await.ok();
    let metadata = catalog.as_ref().and_then(|c| c.novelai_metadata.as_ref());
    let (mut body, streaming) = payload(
        settings,
        model,
        prompt,
        reference,
        &characters,
        character_prompts,
        metadata,
    )?;
    if !character_prompts.is_empty() {
        tracing::info!("[NovelAI] 角色提示词：{character_prompts:?}");
    }
    if !characters.is_empty() {
        let p = &body["parameters"];
        let sizes = characters
            .iter()
            .filter_map(|c| image::load_from_memory(c).ok())
            .map(|i| format!("{}x{}", i.width(), i.height()))
            .collect::<Vec<_>>()
            .join(",");
        tracing::info!(
            "[NovelAI] 角色参考：model={model} 张数={} 尺寸=[{sizes}] 类型={} 强度={} 次级强度={} prompt={prompt}",
            characters.len(),
            p["director_reference_descriptions"][0]["caption"]["base_caption"],
            p["director_reference_strength_values"],
            p["director_reference_secondary_strength_values"],
        );
    }
    if let Some(reference) = reference {
        let width: u32 = body
            .pointer("/parameters/width")
            .and_then(Value::as_u64)
            .context("NovelAI 宽度无效")?
            .try_into()?;
        let height: u32 = body
            .pointer("/parameters/height")
            .and_then(Value::as_u64)
            .context("NovelAI 高度无效")?
            .try_into()?;
        ensure!(
            width > 0
                && height > 0
                && width <= 16_384
                && height <= 16_384
                && u64::from(width) * u64::from(height) <= 32_000_000,
            "NovelAI 参考图目标尺寸过大"
        );
        let reference = reference.to_vec();
        let image =
            tokio::task::spawn_blocking(move || resize_reference(&reference, width, height))
                .await
                .context("处理 NovelAI 参考图失败")??;
        body["parameters"]["image"] =
            json!(base64::engine::general_purpose::STANDARD.encode(image));
    }
    let route = if streaming {
        "ai/generate-image-stream"
    } else {
        "ai/generate-image"
    };
    let response = http
        .post(format!("{}/{route}", settings.base().trim_end_matches('/')))
        .bearer_auth(&settings.api_key)
        .header(
            "accept",
            if streaming {
                "text/event-stream"
            } else {
                "application/json"
            },
        )
        .json(&body)
        .send()
        .await
        .context("发送 NovelAI 图片请求失败")?;
    let status = response.status();
    let bytes = limited_body(
        response,
        if status.is_success() {
            MAX_RESPONSE_BYTES
        } else {
            64 * 1024
        },
    )
    .await?;
    if !status.is_success() {
        let error: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        let detail = error
            .get("message")
            .or_else(|| error.pointer("/error/message"))
            .and_then(Value::as_str)
            .unwrap_or("请检查令牌、模型权限及生成参数");
        anyhow::bail!(
            "NovelAI 返回 HTTP {status}：{}",
            detail
                .replace(&settings.api_key, "[redacted]")
                .chars()
                .take(500)
                .collect::<String>()
        );
    }
    parse_response(&bytes, &settings.api_key)
}

fn resize_reference(bytes: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let image = image::load_from_memory(bytes)?.resize_exact(
        width,
        height,
        image::imageops::FilterType::Lanczos3,
    );
    let mut output = Cursor::new(Vec::new());
    image.write_to(&mut output, image::ImageFormat::Png)?;
    ensure!(
        output.get_ref().len() <= MAX_RESPONSE_BYTES,
        "NovelAI 参考图大小超限"
    );
    Ok(output.into_inner())
}

/// V4.5 角色参考画布：官方三种尺寸中取宽高比最接近的一种。
fn reference_canvas(width: u32, height: u32) -> (u32, u32) {
    let ratio = f64::from(width) / f64::from(height.max(1));
    [(1024, 1536), (1536, 1024), (1472, 1472)]
        .into_iter()
        .min_by(|a, b| {
            let da = (f64::from(a.0) / f64::from(a.1) - ratio).abs();
            let db = (f64::from(b.0) / f64::from(b.1) - ratio).abs();
            da.total_cmp(&db)
        })
        .unwrap()
}

/// V4.5：等比缩放进参考画布居中，透明处与空白处均为黑色，与官方前端一致。
fn pad_character_reference(bytes: &[u8]) -> Result<Vec<u8>> {
    let source = image::load_from_memory(bytes)?.to_rgba8();
    let (width, height) = source.dimensions();
    ensure!(width > 0 && height > 0, "角色参考图尺寸无效");
    let (canvas_w, canvas_h) = reference_canvas(width, height);
    let ratio = f64::from(width) / f64::from(height);
    let (fit_w, fit_h) = if ratio > f64::from(canvas_w) / f64::from(canvas_h) {
        (
            canvas_w,
            ((f64::from(canvas_w) / ratio).round() as u32).clamp(1, canvas_h),
        )
    } else {
        (
            ((f64::from(canvas_h) * ratio).round() as u32).clamp(1, canvas_w),
            canvas_h,
        )
    };
    let resized =
        image::imageops::resize(&source, fit_w, fit_h, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::from_pixel(canvas_w, canvas_h, image::Rgba([0, 0, 0, 255]));
    image::imageops::overlay(
        &mut canvas,
        &resized,
        i64::from((canvas_w - fit_w) / 2),
        i64::from((canvas_h - fit_h) / 2),
    );
    let flat = image::DynamicImage::ImageRgba8(canvas).to_rgb8();
    let mut output = Cursor::new(Vec::new());
    flat.write_to(&mut output, image::ImageFormat::Png)?;
    Ok(output.into_inner())
}

/// V5 角色参考分桶表（约 1MP），取自官方前端。
const REFERENCE_BUCKETS: [(u32, u32); 97] = [
    (256, 4096),
    (256, 4032),
    (256, 3968),
    (256, 3904),
    (256, 3840),
    (256, 3776),
    (256, 3712),
    (256, 3648),
    (256, 3584),
    (256, 3520),
    (256, 3456),
    (256, 3392),
    (256, 3328),
    (320, 3264),
    (320, 3200),
    (320, 3136),
    (320, 3072),
    (320, 3008),
    (320, 2944),
    (320, 2880),
    (320, 2816),
    (320, 2752),
    (384, 2688),
    (384, 2624),
    (384, 2560),
    (384, 2496),
    (384, 2432),
    (384, 2368),
    (448, 2304),
    (448, 2240),
    (448, 2176),
    (448, 2112),
    (512, 2048),
    (512, 1984),
    (512, 1920),
    (512, 1856),
    (576, 1792),
    (576, 1728),
    (576, 1664),
    (640, 1600),
    (640, 1536),
    (704, 1472),
    (704, 1408),
    (768, 1344),
    (768, 1280),
    (832, 1216),
    (896, 1152),
    (960, 1088),
    (1024, 1024),
    (1088, 960),
    (1152, 896),
    (1216, 832),
    (1280, 768),
    (1344, 768),
    (1408, 704),
    (1472, 704),
    (1536, 640),
    (1600, 640),
    (1664, 576),
    (1728, 576),
    (1792, 576),
    (1856, 512),
    (1920, 512),
    (1984, 512),
    (2048, 512),
    (2112, 448),
    (2176, 448),
    (2240, 448),
    (2304, 448),
    (2368, 384),
    (2432, 384),
    (2496, 384),
    (2560, 384),
    (2624, 384),
    (2688, 384),
    (2752, 320),
    (2816, 320),
    (2880, 320),
    (2944, 320),
    (3008, 320),
    (3072, 320),
    (3136, 320),
    (3200, 320),
    (3264, 320),
    (3328, 256),
    (3392, 256),
    (3456, 256),
    (3520, 256),
    (3584, 256),
    (3648, 256),
    (3712, 256),
    (3776, 256),
    (3840, 256),
    (3904, 256),
    (3968, 256),
    (4032, 256),
    (4096, 256),
];

/// 按对数宽高比取最接近的分桶。
fn reference_bucket(width: u32, height: u32) -> (u32, u32) {
    let ratio = (f64::from(width.max(1)) / f64::from(height.max(1))).ln();
    REFERENCE_BUCKETS
        .into_iter()
        .min_by(|a, b| {
            let da = (ratio - (f64::from(a.0) / f64::from(a.1)).ln()).abs();
            let db = (ratio - (f64::from(b.0) / f64::from(b.1)).ln()).abs();
            da.total_cmp(&db)
        })
        .unwrap()
}

/// V5：缩放到覆盖分桶后居中裁切，保留透明通道；尺寸已符合时原样发送。
fn bucket_character_reference(bytes: &[u8]) -> Result<Vec<u8>> {
    let source = image::load_from_memory(bytes)?;
    let (width, height) = (source.width(), source.height());
    ensure!(width > 0 && height > 0, "角色参考图尺寸无效");
    let (bucket_w, bucket_h) = reference_bucket(width, height);
    let mut output = Cursor::new(Vec::new());
    if (width, height) == (bucket_w, bucket_h) {
        source
            .to_rgba8()
            .write_to(&mut output, image::ImageFormat::Png)?;
        return Ok(output.into_inner());
    }
    let scale = f64::max(
        f64::from(bucket_w) / f64::from(width),
        f64::from(bucket_h) / f64::from(height),
    );
    let resize_w = ((f64::from(width) * scale + 0.5).floor() as u32).max(bucket_w);
    let resize_h = ((f64::from(height) * scale + 0.5).floor() as u32).max(bucket_h);
    let resized = image::imageops::resize(
        &source.to_rgba8(),
        resize_w,
        resize_h,
        image::imageops::FilterType::Lanczos3,
    );
    let cropped = image::imageops::crop_imm(
        &resized,
        (resize_w - bucket_w) / 2,
        (resize_h - bucket_h) / 2,
        bucket_w,
        bucket_h,
    )
    .to_image();
    cropped.write_to(&mut output, image::ImageFormat::Png)?;
    Ok(output.into_inner())
}

fn image_from_json(value: &Value) -> Option<String> {
    [
        "/images/0/image",
        "/images/0",
        "/image",
        "/data/0/b64_json",
        "/data/image",
        "/data/image_data",
        "/image_data",
    ]
    .iter()
    .find_map(|path| {
        value
            .pointer(path)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}

fn parse_response(bytes: &[u8], secret: &str) -> Result<String> {
    if bytes.starts_with(b"PK\x03\x04") {
        let mut archive =
            zip::ZipArchive::new(Cursor::new(bytes)).context("NovelAI 返回的 ZIP 无效")?;
        ensure!(archive.len() <= 16, "NovelAI ZIP 文件数过多");
        for index in 0..archive.len() {
            let mut file = archive.by_index(index)?;
            let name = file.name()?.to_lowercase();
            if file.is_dir()
                || !["png", "webp", "jpg", "jpeg"]
                    .iter()
                    .any(|ext| name.ends_with(&format!(".{ext}")))
            {
                continue;
            }
            ensure!(
                file.size() <= MAX_RESPONSE_BYTES as u64,
                "NovelAI 图片解压大小超限"
            );
            let mut image = Vec::new();
            (&mut file)
                .take(MAX_RESPONSE_BYTES as u64 + 1)
                .read_to_end(&mut image)?;
            ensure!(
                image.len() <= MAX_RESPONSE_BYTES,
                "NovelAI 图片解压大小超限"
            );
            return Ok(base64::engine::general_purpose::STANDARD.encode(image));
        }
        anyhow::bail!("NovelAI ZIP 中没有图片");
    }
    if let Ok(json) = serde_json::from_slice::<Value>(bytes) {
        return image_from_json(&json).context("NovelAI JSON 响应中没有图片");
    }
    let text = std::str::from_utf8(bytes)
        .context("NovelAI 未返回 JSON、SSE 或 ZIP 图片")?
        .replace("\r\n", "\n");
    let mut result = None;
    let mut final_seen = false;
    for event in text.split("\n\n") {
        let data = event
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(str::trim_start)
            .collect::<Vec<_>>()
            .join("\n");
        let Ok(value) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        let kind = value
            .get("event_type")
            .or_else(|| value.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if kind.contains("error") || event.lines().any(|line| line.trim() == "event: error") {
            let message = value
                .get("message")
                .or_else(|| value.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("生成流报告失败");
            let message = if secret.is_empty() {
                message.to_owned()
            } else {
                message.replace(secret, "[redacted]")
            };
            anyhow::bail!(
                "NovelAI 图片生成失败：{}",
                message.chars().take(500).collect::<String>()
            );
        }
        let final_event = kind.to_lowercase().contains("final")
            || event.lines().any(|line| {
                line.trim().to_lowercase().starts_with("event:")
                    && line.to_lowercase().contains("final")
            });
        if final_event {
            final_seen = true;
            if let Some(image) = image_from_json(&value) {
                result = Some(image);
            }
        }
    }
    ensure!(final_seen, "NovelAI 生成流提前结束，没有最终图片");
    result.context("NovelAI 生成流中没有最终图片")
}
