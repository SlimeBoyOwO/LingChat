//! MiniMax 官方模型档位与订阅搜索站点。

use anyhow::{Context, Result};
use async_trait::async_trait;
use reqwest::{Client, Url};

use super::base::anthropic::{
    self, AnthropicCatalog, AnthropicProvider, CATALOG_TIMEOUT, ModelCatalog,
};
use crate::ai_service::llm::provider::ThinkEffortsInfo;
use crate::ai_service::llm::{LlmConfig, LlmModelInfo};

const DEFAULT_BASE: &str = "https://api.minimax.cn/anthropic/v1";
const MODEL_MATRIX: &str = "https://platform.minimax.cn/docs/guides/text-models-matrix.md";

pub type MiniMaxProvider = AnthropicProvider<MiniMaxCatalog>;

pub struct MiniMaxCatalog(AnthropicCatalog);

impl MiniMaxProvider {
    pub fn new(cfg: &LlmConfig, http: Client) -> Result<Self> {
        let endpoint = endpoint(&cfg.base_url).context("MiniMax API 地址无效")?;
        Self::from_endpoint(cfg, http, endpoint, MiniMaxCatalog)
    }
}

#[async_trait]
impl ModelCatalog for MiniMaxCatalog {
    async fn list_models(&self, http: &Client) -> Result<Vec<LlmModelInfo>> {
        if !is_official(self.0.endpoint()) {
            return self.0.list_models(http).await;
        }
        let matrix = async {
            http.get(MODEL_MATRIX)
                .timeout(CATALOG_TIMEOUT)
                .send()
                .await?
                .error_for_status()?
                .text()
                .await
        };
        let (models, matrix) = tokio::join!(self.0.list_models(http), matrix);
        let mut models = models?;
        match matrix {
            Ok(text) => apply_efforts(&text, &mut models),
            Err(error) => tracing::warn!("读取 MiniMax 官方推理档位失败：{error:#}"),
        }
        Ok(models)
    }
}

fn endpoint(base: &str) -> Option<Url> {
    anthropic::endpoint(base, DEFAULT_BASE, is_official)
}

fn is_official(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && matches!(
            url.host_str(),
            Some("api.minimax.cn" | "api.minimaxi.com" | "api.minimax.io")
        )
}

pub(crate) fn search_endpoint(base: &str) -> Option<Url> {
    let mut url = endpoint(base).filter(is_official)?;
    url.set_path("/v1/coding_plan/search");
    Some(url)
}

fn inline_code(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

/// 官方参数表的同一行可对应多个模型，档位列表和默认值各占一行。
fn apply_efforts(matrix: &str, models: &mut [LlmModelInfo]) {
    let Some(table) = matrix
        .split("</table>")
        .find(|t| t.contains("`output_config.effort`"))
    else {
        tracing::warn!("MiniMax 模型对比表缺少推理档位");
        return;
    };
    for row in table.split("</tr>") {
        let mut cells = row
            .split("<td>")
            .skip(1)
            .filter_map(|cell| cell.split_once("</td>").map(|(text, _)| text.trim()));
        let (Some(names), Some(_), Some(effort)) = (cells.next(), cells.next(), cells.next())
        else {
            continue;
        };
        let mut lines = effort.lines();
        let valid_efforts: Vec<_> = inline_code(lines.next().unwrap_or_default())
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase()))
            .map(str::to_owned)
            .collect();
        if valid_efforts.is_empty() {
            continue;
        }
        let default_effort = lines
            .flat_map(inline_code)
            .find(|v| valid_efforts.iter().any(|e| e == v))
            .map(str::to_owned);
        let info = ThinkEffortsInfo {
            valid_efforts,
            default_effort,
        };
        for id in inline_code(names) {
            if let Some(model) = models.iter_mut().find(|m| m.id == id) {
                model.supports_reasoning = true;
                model.think_efforts = Some(info.clone());
            }
        }
    }
}
