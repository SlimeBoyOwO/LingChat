//! MiniMax T2A v2 适配器（`POST {api_url}/v1/t2a_v2`）与音色管理接口。
//!
//! 同步合成：请求体带 `model` / `text` / `voice_setting` / `audio_setting`，
//! 音频以 hex 字符串放在 `data.audio`；HTTP 200 也可能带非 0 的 `base_resp.status_code`，
//! 必须一并检查。音色管理：上传复刻音频（`/v1/files/upload`）、快速复刻（`/v1/voice_clone`）、
//! 查询（`/v1/get_voice`）与删除（`/v1/delete_voice`）。

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value as JsonValue, json};

use crate::ai_service::tts::adapters::http_client;
use crate::ai_service::tts::provider::TtsAdapter;

/// 单次合成文本上限（接口限制小于 10000 字符）。
const MAX_TEXT_CHARS: usize = 10_000;
/// 情绪设置里表示「跟随对话情绪」的取值。
const EMOTION_AUTO: &str = "auto";
/// 文档列出的情绪取值。
const EMOTIONS: [&str; 9] = [
    "happy",
    "sad",
    "angry",
    "fearful",
    "disgusted",
    "surprised",
    "calm",
    "fluent",
    "whisper",
];
/// 仅 speech-2.6 系列支持的情绪。
const EMOTIONS_26_ONLY: [&str; 2] = ["fluent", "whisper"];
/// 接口支持的文件格式；全局音频格式不在其中时回退 mp3。
const FORMATS: [&str; 3] = ["mp3", "wav", "flac"];

/// 情绪模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmotionMode {
    /// 按每句台词的情绪标签映射（对应设置值 `auto`）
    Auto,
    /// 不下发 emotion，由模型按文本自动匹配（设置留空）
    Unset,
    /// 固定情绪
    Fixed(&'static str),
}

impl EmotionMode {
    fn parse(setting: &str) -> Self {
        let setting = setting.trim().to_ascii_lowercase();
        match setting.as_str() {
            EMOTION_AUTO => Self::Auto,
            "" => Self::Unset,
            value => match EMOTIONS.iter().copied().find(|known| *known == value) {
                Some(known) => Self::Fixed(known),
                None => {
                    tracing::warn!("MiniMax TTS 不支持情绪 {value}，改由模型自动匹配");
                    Self::Unset
                },
            },
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => EMOTION_AUTO,
            Self::Unset => "",
            Self::Fixed(value) => value,
        }
    }
}

/// 项目情绪标签（`utils/prompt.rs` 的提示词清单与情绪分类器输出）→ MiniMax 情绪。
/// 未识别的标签返回 None，由模型按文本自动匹配。
fn emotion_from_tag(tag: &str) -> Option<&'static str> {
    let mapped = match tag.trim() {
        "高兴" | "兴奋" | "心动" | "情动" | "调皮" | "害羞" | "自信" | "开心" => {
            "happy"
        },
        "惊讶" | "慌张" | "吃惊" => "surprised",
        "害怕" | "紧张" | "担心" | "恐惧" => "fearful",
        "哭泣" | "无奈" | "尴尬" | "无语" | "难为情" | "难过" | "伤心" => "sad",
        "生气" | "愤怒" => "angry",
        "厌恶" => "disgusted",
        "平静" | "正常" | "认真" | "中立" => "calm",
        "happy" | "joy" | "excited" => "happy",
        "sad" => "sad",
        "angry" => "angry",
        "fear" | "fearful" => "fearful",
        "disgust" | "disgusted" => "disgusted",
        "surprise" | "surprised" => "surprised",
        "calm" | "neutral" => "calm",
        _ => return None,
    };
    Some(mapped)
}

/// 项目语音语言 → 接口的 `language_boost` 取值；其余语言不传，由模型自行判断。
fn language_boost(lang: &str) -> Option<&'static str> {
    match lang.trim() {
        "zh" => Some("Chinese"),
        "en" => Some("English"),
        "ja" => Some("Japanese"),
        "ko" => Some("Korean"),
        _ => None,
    }
}

/// 自定义 voice_id 规则：8–256 位，首字符为英文字母，仅含字母、数字、-、_，末位不可为 - 或 _。
pub fn is_valid_voice_id(voice_id: &str) -> bool {
    let bytes = voice_id.as_bytes();
    (8..=256).contains(&bytes.len())
        && bytes[0].is_ascii_alphabetic()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-' || *byte == b'_')
        && !matches!(bytes[bytes.len() - 1], b'-' | b'_')
}

/// 音色查询结果。
#[derive(Debug, Clone, Serialize)]
pub struct MinimaxVoiceInfo {
    pub voice_id: String,
    pub voice_name: Option<String>,
    /// system / voice_cloning / voice_generation
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct MinimaxTtsAdapter {
    api_url: String,
    api_key: String,
    model: String,
    voice_id: String,
    speed: f32,
    vol: f32,
    pitch: i32,
    emotion: EmotionMode,
    format: String,
    language_boost: Option<String>,
}

impl MinimaxTtsAdapter {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        api_url: String,
        api_key: String,
        model: String,
        voice_id: String,
        speed: f32,
        vol: f32,
        pitch: i32,
        emotion: String,
        audio_format: String,
        lang: String,
    ) -> Result<Self> {
        if api_key.trim().is_empty() {
            return Err(anyhow!("未设置 MiniMax TTS API 密钥"));
        }
        if voice_id.trim().is_empty() {
            return Err(anyhow!("未设置 MiniMax TTS 音色 ID"));
        }
        let model = model.trim().to_string();
        if model.is_empty() {
            return Err(anyhow!("未设置 MiniMax TTS 模型"));
        }

        let format = audio_format.trim().to_ascii_lowercase();
        let format = if FORMATS.contains(&format.as_str()) {
            format
        } else {
            "mp3".to_string()
        };

        Ok(Self {
            api_url: base_url(&api_url).to_string(),
            api_key: api_key.trim().to_string(),
            model,
            voice_id: voice_id.trim().to_string(),
            speed: speed.clamp(0.5, 2.0),
            vol: vol.clamp(0.01, 10.0),
            pitch: pitch.clamp(-12, 12),
            emotion: EmotionMode::parse(&emotion),
            format,
            language_boost: language_boost(&lang).map(str::to_string),
        })
    }

    /// 实际请求的音频格式，调用方据此统一文件扩展名。
    pub fn audio_format(&self) -> &str {
        &self.format
    }

    /// 本次请求下发的情绪：跟随对话时按台词的情绪标签映射；
    /// 固定情绪受模型限制（fluent / whisper 仅 speech-2.6 系列）时退回自动匹配。
    fn resolve_emotion(&self, emo: &str) -> Option<&'static str> {
        let emotion = match self.emotion {
            EmotionMode::Auto => emotion_from_tag(emo),
            EmotionMode::Fixed(value) => Some(value),
            EmotionMode::Unset => None,
        };
        match emotion {
            Some(value)
                if EMOTIONS_26_ONLY.contains(&value) && !self.model.starts_with("speech-2.6") =>
            {
                tracing::warn!(
                    "情绪 {value} 仅 speech-2.6 系列支持，{} 改由模型自动匹配",
                    self.model
                );
                None
            },
            other => other,
        }
    }
}

#[async_trait]
impl TtsAdapter for MinimaxTtsAdapter {
    async fn generate_voice(&self, text: &str, emo: &str) -> Result<Vec<u8>> {
        let text = text.trim();
        if text.is_empty() {
            return Err(anyhow!("MiniMax TTS 输入文本为空"));
        }
        if text.chars().count() >= MAX_TEXT_CHARS {
            return Err(anyhow!("MiniMax TTS 输入文本超过 {MAX_TEXT_CHARS} 字符"));
        }

        let body = T2aRequest {
            model: &self.model,
            text,
            stream: false,
            voice_setting: VoiceSetting {
                voice_id: &self.voice_id,
                speed: self.speed,
                vol: self.vol,
                pitch: self.pitch,
                emotion: self.resolve_emotion(emo),
            },
            audio_setting: AudioSetting {
                sample_rate: 32_000,
                format: &self.format,
                channel: 1,
            },
            language_boost: self.language_boost.as_deref(),
        };

        let response = http_client()
            .post(format!("{}/v1/t2a_v2", self.api_url))
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await?;
        let parsed: T2aResponse = read_json(response, "语音合成").await?;
        check_base_resp("语音合成", &parsed.base_resp)?;
        let audio = parsed
            .data
            .and_then(|data| data.audio)
            .filter(|audio| !audio.is_empty())
            .ok_or_else(|| anyhow!("MiniMax TTS 响应缺少音频数据"))?;
        decode_hex(&audio)
    }

    fn get_params(&self) -> HashMap<String, JsonValue> {
        HashMap::from([
            ("api_url".into(), json!(self.api_url)),
            ("model".into(), json!(self.model)),
            ("voice_id".into(), json!(self.voice_id)),
            ("speed".into(), json!(self.speed)),
            ("vol".into(), json!(self.vol)),
            ("pitch".into(), json!(self.pitch)),
            ("emotion".into(), json!(self.emotion.as_str())),
            ("format".into(), json!(self.format)),
            ("language_boost".into(), json!(self.language_boost)),
        ])
    }
}

/// 查询账号下可用的全部音色（`POST {api_url}/v1/get_voice`）。
pub async fn fetch_voices(api_url: &str, api_key: &str) -> Result<Vec<MinimaxVoiceInfo>> {
    let response = http_client()
        .post(format!("{}/v1/get_voice", base_url(api_url)))
        .bearer_auth(api_key.trim())
        .json(&json!({ "voice_type": "all" }))
        .send()
        .await?;
    let parsed: GetVoiceResponse = read_json(response, "音色查询").await?;
    check_base_resp("音色查询", &parsed.base_resp)?;

    let mut voices = Vec::new();
    for (kind, entries) in [
        ("system", parsed.system_voice),
        ("voice_cloning", parsed.voice_cloning),
        ("voice_generation", parsed.voice_generation),
    ] {
        for entry in entries {
            let voice_id = entry.voice_id.trim();
            if voice_id.is_empty() {
                continue;
            }
            voices.push(MinimaxVoiceInfo {
                voice_id: voice_id.to_string(),
                voice_name: entry
                    .voice_name
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty()),
                kind: kind.to_string(),
            });
        }
    }
    Ok(voices)
}

/// 上传复刻音频（`purpose=voice_clone`）或示例音频（`purpose=prompt_audio`），返回 `file_id`。
pub async fn upload_voice_file(
    api_url: &str,
    api_key: &str,
    path: &Path,
    purpose: &str,
) -> Result<i64> {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "sample.wav".to_string());
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| anyhow!("读取音频文件失败: {e}"))?;
    let form = reqwest::multipart::Form::new()
        .text("purpose", purpose.to_string())
        .part(
            "file",
            reqwest::multipart::Part::bytes(bytes)
                .file_name(file_name)
                .mime_str("application/octet-stream")?,
        );

    let response = http_client()
        .post(format!("{}/v1/files/upload", base_url(api_url)))
        .bearer_auth(api_key.trim())
        .multipart(form)
        .send()
        .await?;
    let parsed: UploadResponse = read_json(response, "音频上传").await?;
    check_base_resp("音频上传", &parsed.base_resp)?;
    parsed
        .file
        .map(|file| file.file_id)
        .ok_or_else(|| anyhow!("MiniMax 音频上传响应缺少 file_id"))
}

/// 音色快速复刻。同时给出 `text` 与 `model` 时返回试听音频链接。
pub async fn clone_voice(
    api_url: &str,
    api_key: &str,
    file_id: i64,
    voice_id: &str,
    text: Option<&str>,
    model: Option<&str>,
) -> Result<Option<String>> {
    let mut body = json!({ "file_id": file_id, "voice_id": voice_id });
    if let (Some(text), Some(model)) = (text, model) {
        body["text"] = json!(text);
        body["model"] = json!(model);
    }

    let response = http_client()
        .post(format!("{}/v1/voice_clone", base_url(api_url)))
        .bearer_auth(api_key.trim())
        .json(&body)
        .send()
        .await?;
    let parsed: CloneResponse = read_json(response, "音色复刻").await?;
    check_base_resp("音色复刻", &parsed.base_resp)?;
    Ok(parsed.demo_audio.filter(|audio| !audio.trim().is_empty()))
}

/// 删除克隆或生成的音色（`voice_type` 取 `voice_cloning` / `voice_generation`）。
pub async fn delete_voice(
    api_url: &str,
    api_key: &str,
    voice_type: &str,
    voice_id: &str,
) -> Result<()> {
    let response = http_client()
        .post(format!("{}/v1/delete_voice", base_url(api_url)))
        .bearer_auth(api_key.trim())
        .json(&json!({ "voice_type": voice_type, "voice_id": voice_id }))
        .send()
        .await?;
    let parsed: DeleteResponse = read_json(response, "音色删除").await?;
    check_base_resp("音色删除", &parsed.base_resp)
}

fn base_url(api_url: &str) -> &str {
    api_url.trim().trim_end_matches('/')
}

/// 读取响应并校验 HTTP 状态。
async fn read_json<T: DeserializeOwned>(response: reqwest::Response, action: &str) -> Result<T> {
    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        return Err(anyhow!("MiniMax {action}失败: HTTP {status}: {detail}"));
    }
    Ok(response.json().await?)
}

/// 校验业务状态码（HTTP 200 也可能带非 0 的 `status_code`）。
fn check_base_resp(action: &str, base_resp: &BaseResp) -> Result<()> {
    if base_resp.status_code == 0 {
        return Ok(());
    }
    let hint = if base_resp.status_code == 2038 {
        "（账号无复刻权限，请先完成个人或企业认证）"
    } else {
        ""
    };
    Err(anyhow!(
        "MiniMax {action}失败 ({}): {}{hint}",
        base_resp.status_code,
        base_resp.status_msg
    ))
}

fn hex_value(byte: u8) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(anyhow!("音频 hex 含非法字符")),
    }
}

fn decode_hex(hex: &str) -> Result<Vec<u8>> {
    let bytes = hex.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(anyhow!("音频 hex 长度为奇数"));
    }
    bytes
        .chunks_exact(2)
        .map(|pair| Ok((hex_value(pair[0])? << 4) | hex_value(pair[1])?))
        .collect()
}

#[derive(Serialize)]
struct T2aRequest<'a> {
    model: &'a str,
    text: &'a str,
    stream: bool,
    voice_setting: VoiceSetting<'a>,
    audio_setting: AudioSetting<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language_boost: Option<&'a str>,
}

#[derive(Serialize)]
struct VoiceSetting<'a> {
    voice_id: &'a str,
    speed: f32,
    vol: f32,
    pitch: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    emotion: Option<&'a str>,
}

#[derive(Serialize)]
struct AudioSetting<'a> {
    sample_rate: u32,
    format: &'a str,
    channel: u8,
}

#[derive(Deserialize)]
struct T2aResponse {
    #[serde(default)]
    data: Option<T2aData>,
    #[serde(default)]
    base_resp: BaseResp,
}

#[derive(Deserialize)]
struct T2aData {
    #[serde(default)]
    audio: Option<String>,
}

#[derive(Deserialize)]
struct GetVoiceResponse {
    #[serde(default)]
    system_voice: Vec<VoiceEntry>,
    #[serde(default)]
    voice_cloning: Vec<VoiceEntry>,
    #[serde(default)]
    voice_generation: Vec<VoiceEntry>,
    #[serde(default)]
    base_resp: BaseResp,
}

#[derive(Deserialize)]
struct VoiceEntry {
    voice_id: String,
    #[serde(default)]
    voice_name: Option<String>,
}

#[derive(Deserialize)]
struct UploadResponse {
    #[serde(default)]
    file: Option<UploadedFile>,
    #[serde(default)]
    base_resp: BaseResp,
}

#[derive(Deserialize)]
struct UploadedFile {
    file_id: i64,
}

#[derive(Deserialize)]
struct CloneResponse {
    #[serde(default)]
    demo_audio: Option<String>,
    #[serde(default)]
    base_resp: BaseResp,
}

#[derive(Deserialize)]
struct DeleteResponse {
    #[serde(default)]
    base_resp: BaseResp,
}

#[derive(Default, Deserialize)]
struct BaseResp {
    #[serde(default)]
    status_code: i64,
    #[serde(default)]
    status_msg: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(model: &str, emotion: &str, audio_format: &str) -> MinimaxTtsAdapter {
        MinimaxTtsAdapter::new(
            "https://api.minimax.cn/".to_string(),
            "key".to_string(),
            model.to_string(),
            "female-shaonv".to_string(),
            1.0,
            1.0,
            0,
            emotion.to_string(),
            audio_format.to_string(),
            "ja".to_string(),
        )
        .expect("参数齐全时应构造成功")
    }

    #[test]
    fn new_clamps_ranges_and_normalizes_input() {
        let item = adapter("speech-2.8-hd", "", "WAV");
        assert_eq!(item.api_url, "https://api.minimax.cn");
        assert_eq!(item.format, "wav");
        assert_eq!(item.language_boost.as_deref(), Some("Japanese"));
        assert_eq!(item.emotion, EmotionMode::Unset);

        let clamped = MinimaxTtsAdapter::new(
            "https://api.minimax.cn".to_string(),
            "key".to_string(),
            "speech-2.8-hd".to_string(),
            "female-shaonv".to_string(),
            9.0,
            0.0,
            -40,
            String::new(),
            "mp3".to_string(),
            "zh".to_string(),
        )
        .expect("参数齐全时应构造成功");
        assert_eq!(clamped.speed, 2.0);
        assert_eq!(clamped.vol, 0.01);
        assert_eq!(clamped.pitch, -12);
        assert_eq!(clamped.language_boost.as_deref(), Some("Chinese"));
        assert_eq!(clamped.format, "mp3");
    }

    #[test]
    fn new_requires_key_voice_and_model() {
        let build = |key: &str, voice: &str, model: &str| {
            MinimaxTtsAdapter::new(
                "https://api.minimax.cn".to_string(),
                key.to_string(),
                model.to_string(),
                voice.to_string(),
                1.0,
                1.0,
                0,
                String::new(),
                "mp3".to_string(),
                "zh".to_string(),
            )
        };
        assert!(build(" ", "female-shaonv", "speech-2.8-hd").is_err());
        assert!(build("key", " ", "speech-2.8-hd").is_err());
        assert!(build("key", "female-shaonv", " ").is_err());
    }

    #[test]
    fn emotion_mode_follows_conversation_when_auto() {
        let item = adapter("speech-2.8-hd", "auto", "mp3");
        assert_eq!(item.resolve_emotion("高兴"), Some("happy"));
        assert_eq!(item.resolve_emotion("惊讶"), Some("surprised"));
        assert_eq!(item.resolve_emotion("害怕"), Some("fearful"));
        assert_eq!(item.resolve_emotion("哭泣"), Some("sad"));
        assert_eq!(item.resolve_emotion("生气"), Some("angry"));
        assert_eq!(item.resolve_emotion("厌恶"), Some("disgusted"));
        assert_eq!(item.resolve_emotion("平静"), Some("calm"));
        assert_eq!(item.resolve_emotion("不确定"), None);
        assert_eq!(item.resolve_emotion(""), None);
    }

    #[test]
    fn emotion_mode_fixed_and_unset() {
        let fixed = adapter("speech-2.8-hd", "Happy", "mp3");
        assert_eq!(fixed.resolve_emotion("生气"), Some("happy"));
        let unknown = adapter("speech-2.8-hd", "excited", "mp3");
        assert_eq!(unknown.emotion, EmotionMode::Unset);
        let unset = adapter("speech-2.8-hd", "", "mp3");
        assert_eq!(unset.resolve_emotion("高兴"), None);
    }

    #[test]
    fn emotion_respects_model_limits() {
        let turbo = adapter("speech-2.8-turbo", "whisper", "mp3");
        assert_eq!(turbo.resolve_emotion(""), None);
        let older = adapter("speech-2.6-hd", "whisper", "mp3");
        assert_eq!(older.resolve_emotion(""), Some("whisper"));
        let fluent = adapter("speech-2.6-turbo", "fluent", "mp3");
        assert_eq!(fluent.resolve_emotion(""), Some("fluent"));
    }

    #[test]
    fn validates_custom_voice_id() {
        assert!(is_valid_voice_id("MiniMax001"));
        assert!(is_valid_voice_id("my_voice-01"));
        assert!(!is_valid_voice_id("short12"));
        assert!(!is_valid_voice_id("1MiniMax001"));
        assert!(!is_valid_voice_id("MiniMax001_"));
        assert!(!is_valid_voice_id("Mini Max001"));
        assert!(!is_valid_voice_id("音色自定义001"));
    }

    #[test]
    fn decodes_hex_audio() {
        let decoded = decode_hex("4944330400ff").expect("合法 hex");
        assert_eq!(decoded, vec![0x49, 0x44, 0x33, 0x04, 0x00, 0xff]);
        assert!(decode_hex("abc").is_err());
        assert!(decode_hex("zz").is_err());
        assert_eq!(decode_hex("").expect("空串"), Vec::<u8>::new());
    }

    #[test]
    fn parses_api_responses() {
        let ok: T2aResponse = serde_json::from_str(
            r#"{"data":{"audio":"4944","status":2},"base_resp":{"status_code":0,"status_msg":"success"}}"#,
        )
        .expect("合成响应应能解析");
        assert!(check_base_resp("语音合成", &ok.base_resp).is_ok());
        assert_eq!(ok.data.and_then(|data| data.audio).as_deref(), Some("4944"));

        let failed: T2aResponse = serde_json::from_str(
            r#"{"data":null,"base_resp":{"status_code":1008,"status_msg":"insufficient balance"}}"#,
        )
        .expect("失败响应应能解析");
        let error = check_base_resp("语音合成", &failed.base_resp).expect_err("非 0 状态码应报错");
        assert!(error.to_string().contains("1008"));
        assert!(failed.data.is_none());

        let no_permission: BaseResp =
            serde_json::from_str(r#"{"status_code":2038,"status_msg":"no permission"}"#)
                .expect("状态应能解析");
        let error = check_base_resp("音色复刻", &no_permission).expect_err("2038 应报错");
        assert!(error.to_string().contains("认证"));

        let voices: GetVoiceResponse = serde_json::from_str(
            r#"{"system_voice":[{"voice_id":"male-qn-qingse","voice_name":"青涩青年音色"}],
                "voice_cloning":[],"base_resp":{"status_code":0,"status_msg":"success"}}"#,
        )
        .expect("音色响应应能解析");
        assert_eq!(voices.system_voice.len(), 1);
        assert!(voices.voice_generation.is_empty());

        let upload: UploadResponse = serde_json::from_str(
            r#"{"file":{"file_id":123456789,"bytes":1024},"base_resp":{"status_code":0}}"#,
        )
        .expect("上传响应应能解析");
        assert_eq!(upload.file.map(|file| file.file_id), Some(123456789));

        let cloned: CloneResponse = serde_json::from_str(
            r#"{"demo_audio":"https://example.com/demo.mp3","base_resp":{"status_code":0}}"#,
        )
        .expect("复刻响应应能解析");
        assert_eq!(
            cloned.demo_audio.as_deref(),
            Some("https://example.com/demo.mp3")
        );
    }
}
