//! Codex 订阅的图片适配器，复用现有登录凭据并读取公开模型目录。

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use base64::Engine;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::CodexImageBackground;
use super::super::catalog::{cache_key, cached_catalog, fetch_api_catalog};
use super::super::http::{limited_body, read_openai_image, validate_url};
use super::super::provider::{ImageModelCatalog, ImageProvider};
use super::super::{GenerateImageRequest, ImageGenerationSettings};
use crate::ai_service::llm::codex_auth;

const CODEX_BASE: &str = "https://chatgpt.com/backend-api/codex";
const CODEX_CATALOG: &str = "https://developers.openai.com/api/docs/models";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CodexOutputOptions {
    #[serde(rename = "codex_output_format")]
    output_format: String,
    #[serde(rename = "codex_output_compression")]
    output_compression: Option<u8>,
    #[serde(rename = "codex_moderation")]
    moderation: String,
    #[serde(rename = "codex_input_fidelity")]
    input_fidelity: String,
}

impl CodexOutputOptions {
    pub(crate) fn normalize(&mut self) {
        self.output_format = self.output_format.trim().to_ascii_lowercase();
        if !matches!(self.output_format.as_str(), "jpeg" | "webp") {
            self.output_format.clear();
        }
        self.output_compression = self
            .output_compression
            .filter(|_| !self.output_format.is_empty())
            .map(|value| value.min(100));
        self.moderation = self.moderation.trim().to_ascii_lowercase();
        if self.moderation != "low" {
            self.moderation.clear();
        }
        self.input_fidelity = self.input_fidelity.trim().to_ascii_lowercase();
        if !matches!(self.input_fidelity.as_str(), "low" | "high") {
            self.input_fidelity.clear();
        }
    }

    fn write_to(&self, body: &mut Value) {
        if !self.output_format.is_empty() {
            body["output_format"] = json!(self.output_format);
            if let Some(compression) = self.output_compression {
                body["output_compression"] = json!(compression);
            }
        }
        if !self.moderation.is_empty() {
            body["moderation"] = json!(self.moderation);
        }
        if body["images"].is_array() && !self.input_fidelity.is_empty() {
            body["input_fidelity"] = json!(self.input_fidelity);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodexParameters {
    size: Option<String>,
    quality: Option<String>,
    background: Option<CodexImageBackground>,
    output_format: Option<String>,
    output_compression: Option<u8>,
    moderation: Option<String>,
    input_fidelity: Option<String>,
}

impl CodexParameters {
    pub(super) fn apply(self, settings: &mut ImageGenerationSettings) {
        if let Some(size) = self.size {
            settings.size = size;
        }
        if let Some(quality) = self.quality {
            settings.quality = quality;
        }
        if let Some(background) = self.background {
            settings.codex_background = background;
        }
        let output = &mut settings.output;
        if let Some(format) = self.output_format {
            output.output_format = format;
        }
        output.output_compression = self.output_compression.or(output.output_compression);
        if let Some(moderation) = self.moderation {
            output.moderation = moderation;
        }
        if let Some(fidelity) = self.input_fidelity {
            output.input_fidelity = fidelity;
        }
    }
}

pub struct CodexImageProvider {
    settings: ImageGenerationSettings,
}

impl CodexImageProvider {
    fn validate_output(&self, model: &str) -> Result<()> {
        let output = &self.settings.output;
        ensure!(
            self.settings.codex_background != CodexImageBackground::Transparent
                || output.output_format != "jpeg",
            "透明背景仅支持 PNG/WebP 输出格式，请调整输出格式或背景"
        );
        let auto_fidelity = model == "gpt-image-2"
            || model.starts_with("gpt-image-2-")
            || model.starts_with("gpt-image-2.");
        ensure!(
            output.input_fidelity.is_empty() || !auto_fidelity,
            "当前 Codex 模型自动以高保真处理输入图，无需设置输入保真度"
        );
        Ok(())
    }

    fn with_provider_options(&self, mut body: Value, model: &str) -> Result<Value> {
        let background = self.settings.codex_background;
        self.validate_output(model)?;
        self.settings.output.write_to(&mut body);
        if body["background"] == "auto" {
            validate_background(model, background)?;
            body["background"] = json!(background);
        }
        Ok(body)
    }

    pub fn new(settings: &ImageGenerationSettings) -> Self {
        Self {
            settings: settings.clone(),
        }
    }
}

#[async_trait]
impl ImageProvider for CodexImageProvider {
    fn validate(&self) -> Result<()> {
        validate_background(&self.settings.model, self.settings.codex_background)
            .and_then(|_| self.validate_output(&self.settings.model))
    }

    async fn list_models(&self, http: &Client, refresh: bool) -> Result<ImageModelCatalog> {
        let source = if self.settings.models_url.is_empty() {
            CODEX_CATALOG
        } else {
            &self.settings.models_url
        };
        validate_url(source)?;
        cached_catalog(cache_key("codex", source, ""), refresh, || async {
            // 模型目录不接收 Codex 订阅凭据。
            if !self.settings.models_url.is_empty() {
                return fetch_api_catalog(http, source, CODEX_BASE, "").await;
            }
            let response = http
                .get(source)
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .context("请求图片模型目录失败")?;
            ensure!(
                response.status().is_success(),
                "模型目录返回 HTTP {}",
                response.status()
            );
            let bytes = limited_body(response, 4 * 1024 * 1024).await?;
            Ok(ImageModelCatalog {
                models: parse_official_catalog(std::str::from_utf8(&bytes)?)?,
                source: source.into(),
                warning: "公开图片目录；实际调用权限以订阅账号回执为准".into(),
                allow_automatic: true,
                novelai_metadata: None,
            })
        })
        .await
    }

    async fn generate(
        &self,
        http: &Client,
        model: &str,
        request: &GenerateImageRequest,
        reference: Option<&[u8]>,
    ) -> Result<String> {
        let credential = codex_auth::get_valid_credential(http)
            .await?
            .context("请先在大模型管理中登录 Codex 订阅")?;
        let route = if reference.is_some() {
            "images/edits"
        } else {
            "images/generations"
        };
        let mut body = json!({
            "prompt": request.prompt.trim(), "model": model,
            "background": "auto", "size": "auto", "quality": "auto"
        });
        for (field, value) in [
            ("size", &self.settings.size),
            ("quality", &self.settings.quality),
        ] {
            if !value.is_empty() {
                body[field] = json!(value);
            }
        }
        if let Some(image) = reference {
            body["images"] = json!([{"image_url": format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(image))}]);
        }
        let response = http
            .post(format!("{CODEX_BASE}/{route}"))
            .bearer_auth(&credential.access)
            .header("chatgpt-account-id", credential.account_id)
            .header("originator", "codex_cli_rs")
            .json(&self.with_provider_options(body, model)?)
            .send()
            .await
            .context("发送图片生成请求失败")?;
        read_openai_image(http, response, &credential.access).await
    }
}

fn parse_official_catalog(html: &str) -> Result<Vec<String>> {
    let pattern = Regex::new(r#"/api/docs/models/(gpt-image-[a-z0-9.-]+)"#)?;
    let dated = Regex::new(r"-\d{4}-\d{2}-\d{2}$")?;
    let mut seen = HashSet::new();
    let mut models: Vec<_> = pattern
        .captures_iter(html)
        .filter_map(|matched| {
            let id = matched[1].to_string();
            (!dated.is_match(&id) && seen.insert(id.clone())).then_some(id)
        })
        .collect();
    let version = |id: &str| {
        id.trim_start_matches("gpt-image-")
            .split('-')
            .next()
            .unwrap_or("")
            .split('.')
            .filter_map(|part| part.parse::<u32>().ok())
            .collect::<Vec<_>>()
    };
    models.sort_by_key(|id| std::cmp::Reverse(version(id)));
    ensure!(
        !models.is_empty(),
        "官方目录未返回图片模型，请重试或手动填写；没有使用内置模型列表"
    );
    Ok(models)
}

fn validate_background(model: &str, background: CodexImageBackground) -> Result<()> {
    ensure!(
        background != CodexImageBackground::Transparent
            || !(model == "gpt-image-2" || model.starts_with("gpt-image-2-")),
        "当前 Codex 模型不支持透明背景，请选择自动或不透明"
    );
    Ok(())
}
