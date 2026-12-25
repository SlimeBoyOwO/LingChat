//! Aniwaffle 云端语音合成适配器（OpenAI 兼容端点，返回 48 kHz WAV）。

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use regex::{Captures, Regex};
use serde_json::{Value as JsonValue, json};
use tokio::sync::Semaphore;

use crate::ai_service::tts::adapters::http_client;
use crate::ai_service::tts::provider::TtsAdapter;

const API_URL: &str = "https://aniwaffle.com/v1/audio/speech";
const CLIENT: &str = concat!("lingchat/", env!("CARGO_PKG_VERSION"));

/// 各句并发合成，免费账号最多同时 3 个请求，这里全局限制为 2 个。
static REQUEST_GATE: Semaphore = Semaphore::const_new(2);

/// 依次匹配：已转义的字符、声音标签、需要转义的字符。
static MARKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\\[\[<\\]|\[(?:sighing|gasping|panting|sniffing|laughing|groaning|crying|coughing|licking)\]|[\[<\\]",
    )
    .expect("invalid regex")
});

pub struct AniwaffleAdapter {
    api_url: String,
    api_key: String,
    model: String,
    voice: String,
}

impl AniwaffleAdapter {
    pub fn new(api_key: &str, model: &str, voice: &str, lang: &str) -> Result<Self> {
        if !matches!(lang, "ja" | "en") {
            return Err(anyhow!("语音语言只支持日语和英语"));
        }
        let api_key = api_key.trim();
        if api_key.is_empty() || !api_key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(anyhow!("Aniwaffle API 密钥未设置或含有无效字符"));
        }
        Ok(Self {
            api_url: API_URL.to_string(),
            api_key: api_key.to_string(),
            model: model.trim().to_string(),
            voice: voice_id(voice).to_string(),
        })
    }
}

/// 内置音色可以写名字，其余按音色 ID 原样使用，留空为 Kohana。
fn voice_id(voice: &str) -> &str {
    let voice = voice.trim();
    match voice.to_ascii_lowercase().as_str() {
        "" | "kohana" => "builtin_voice_068",
        "miharu" => "builtin_voice_067",
        "shiho" => "builtin_voice_069",
        _ => voice,
    }
}

fn emotion_tag(emo: &str) -> Option<&'static str> {
    match emo.trim() {
        "高兴" | "兴奋" | "心动" | "情动" | "调皮" | "自信" => Some("happy"),
        "哭泣" | "伤心" | "难过" => Some("sad"),
        "生气" => Some("angry"),
        "害怕" | "担心" | "紧张" | "慌张" => Some("afraid"),
        "厌恶" => Some("disgusted"),
        "惊讶" => Some("surprised"),
        "害羞" | "难为情" | "尴尬" => Some("embarrassed"),
        _ => None,
    }
}

fn tagged_text(text: &str, emo: &str) -> String {
    let text = MARKUP.replace_all(text.trim(), |m: &Captures| match &m[0] {
        c @ ("[" | "<" | "\\") => format!("\\{c}"),
        kept => kept.to_string(),
    });
    match emotion_tag(emo) {
        Some(tag) => format!("<{tag}>{text}</{tag}>"),
        None => text.into_owned(),
    }
}

#[async_trait]
impl TtsAdapter for AniwaffleAdapter {
    async fn generate_voice(&self, text: &str, emo: &str) -> Result<Vec<u8>> {
        let _permit = REQUEST_GATE.acquire().await?;
        // 只请求一次：重发可能重复计费
        let resp = http_client()
            .post(&self.api_url)
            .timeout(Duration::from_secs(60))
            .bearer_auth(&self.api_key)
            .header("X-Aniwaffle-Client", CLIENT)
            .json(&json!({
                "model": self.model,
                "voice": self.voice,
                "input": tagged_text(text, emo),
                "response_format": "wav",
            }))
            .send()
            .await
            .map_err(request_error)?;
        let status = resp.status();
        if !status.is_success() {
            let body: JsonValue = resp.json().await.unwrap_or_default();
            let code = body["code"].as_str().unwrap_or("HTTP_ERROR");
            let detail = body["detail"]
                .as_str()
                .unwrap_or_default()
                .replace(&self.api_key, "***");
            let detail: String = detail.chars().take(300).collect();
            let charged = if status.is_server_error() {
                "，这一句可能已计费"
            } else {
                ""
            };
            return Err(anyhow!(
                "Aniwaffle 合成失败{charged}: {code}: {detail} (HTTP {status})"
            ));
        }
        Ok(resp.bytes().await.map_err(request_error)?.to_vec())
    }

    fn get_params(&self) -> HashMap<String, JsonValue> {
        HashMap::from([
            ("model".into(), json!(self.model)),
            ("voice".into(), json!(self.voice)),
        ])
    }
}

fn request_error(error: reqwest::Error) -> anyhow::Error {
    let what = if error.is_connect() {
        "无法连接 Aniwaffle"
    } else {
        "Aniwaffle 请求中断，这一句可能已计费"
    };
    anyhow!("{what}: {:#}", anyhow::Error::from(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::http::{HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    use axum::{Json, Router, routing::post};

    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/audio/speech", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }

    fn adapter(url: &str) -> AniwaffleAdapter {
        AniwaffleAdapter {
            api_url: url.to_string(),
            ..AniwaffleAdapter::new(" test-key\n", "waffle:test", "Miharu", "ja").unwrap()
        }
    }

    #[test]
    fn 情绪标签包住文本并转义其余符号() {
        assert_eq!(tagged_text(" 嬉しい！ ", "高兴"), "<happy>嬉しい！</happy>");
        assert_eq!(tagged_text("そう。", "平静"), "そう。");
        assert_eq!(
            tagged_text(r"[laughing] [笑] List<int> \[ok\] a\b", ""),
            r"[laughing] \[笑] List\<int> \[ok\\] a\\b"
        );
    }

    #[test]
    fn 音色可写名字或标识() {
        assert_eq!(voice_id(""), "builtin_voice_068");
        assert_eq!(voice_id(" shiho "), "builtin_voice_069");
        assert_eq!(voice_id("voice_abc"), "voice_abc");
    }

    #[test]
    fn 无效密钥和其他语言不发请求() {
        for key in ["", "a b", "密钥"] {
            assert!(AniwaffleAdapter::new(key, "m", "", "ja").is_err());
        }
        assert!(AniwaffleAdapter::new("k", "m", "", "en").is_ok());
        assert!(AniwaffleAdapter::new("k", "m", "", "zh").is_err());
    }

    #[tokio::test]
    async fn 请求内容与并发上限() {
        static RUNNING: AtomicUsize = AtomicUsize::new(0);
        static PEAK: AtomicUsize = AtomicUsize::new(0);
        let url = serve(Router::new().route(
            "/v1/audio/speech",
            post(
                |headers: HeaderMap, Json(body): Json<JsonValue>| async move {
                    PEAK.fetch_max(RUNNING.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    RUNNING.fetch_sub(1, Ordering::SeqCst);
                    assert_eq!(headers["authorization"], "Bearer test-key");
                    assert_eq!(
                        headers["x-aniwaffle-client"],
                        concat!("lingchat/", env!("CARGO_PKG_VERSION"))
                    );
                    body.to_string()
                },
            ),
        ))
        .await;
        let adapter = Arc::new(adapter(&url));
        let sent = futures_util::future::join_all(
            (0..5).map(|_| adapter.generate_voice("こんにちは", "生气")),
        )
        .await;
        for body in sent {
            let body: JsonValue = serde_json::from_slice(&body.unwrap()).unwrap();
            assert_eq!(
                body,
                json!({
                    "model": "waffle:test",
                    "voice": "builtin_voice_067",
                    "input": "<angry>こんにちは</angry>",
                    "response_format": "wav",
                })
            );
        }
        assert_eq!(PEAK.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn 失败只请求一次并说明原因() {
        static REQUESTS: AtomicUsize = AtomicUsize::new(0);
        let url = serve(Router::new().route(
            "/v1/audio/speech",
            post(|| async {
                let status = match REQUESTS.fetch_add(1, Ordering::SeqCst) {
                    0 => StatusCode::UNAUTHORIZED,
                    _ => StatusCode::SERVICE_UNAVAILABLE,
                };
                (status, Json(json!({"code": "x", "detail": "Bad test-key"}))).into_response()
            }),
        ))
        .await;
        for (count, expected) in [
            (1, "Aniwaffle 合成失败: x: Bad *** (HTTP 401 Unauthorized)"),
            (
                2,
                "Aniwaffle 合成失败，这一句可能已计费: x: Bad *** (HTTP 503 Service Unavailable)",
            ),
        ] {
            let error = adapter(&url).generate_voice("a", "").await.unwrap_err();
            assert_eq!(error.to_string(), expected);
            assert_eq!(REQUESTS.load(Ordering::SeqCst), count);
        }
    }

    #[tokio::test]
    async fn 只在可能已计费时提醒() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { drop(listener.accept().await) });
        let lost = adapter(&url).generate_voice("a", "").await.unwrap_err();
        assert!(lost.to_string().contains("可能已计费"), "{lost}");
        server.await.unwrap();
        let refused = adapter(&url).generate_voice("a", "").await.unwrap_err();
        assert!(!refused.to_string().contains("可能已计费"), "{refused}");
    }
}
