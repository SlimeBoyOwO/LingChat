//! TTS 引擎配置（适配器 URL、音频格式、语言等），从 settings.json 统一加载。
//!
//! 对标 Python 侧通过 `os.environ` / `.env` 管理的 TTS 相关环境变量。
//!
//! 设计原则：默认值在 `default_*()` 函数和 `Default` 实现中定义一次，
//! `from_store()` 通过调用相同的 `default_*()` 函数引用这些默认值。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

use super::keys;

// ========== TtsConfig 结构体 ==========

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsConfig {
    /// Simple-Vits-API 服务地址（VITS 适配器）
    #[serde(default = "default_simple_vits_url")]
    pub simple_vits_api_url: String,
    /// Simple-Vits-API 服务地址（Bert-Vits2 适配器，可能与 VITS 共用同一服务）
    #[serde(default = "default_bv2_url")]
    pub bv2_api_url: String,
    /// GPT-SoVITS 服务地址
    #[serde(default = "default_gsv_url")]
    pub gsv_api_url: String,
    /// Style-Bert-Vits2 本地服务地址
    #[serde(default = "default_sbv2_url")]
    pub sbv2_api_url: String,
    /// SBV2 API 服务地址
    #[serde(default = "default_sbv2api_url")]
    pub sbv2api_api_url: String,
    /// AIVIS 云 API 地址
    #[serde(default = "default_aivis_url")]
    pub aivis_api_url: String,
    /// AIVIS API 密钥
    #[serde(default)]
    pub aivis_api_key: Option<String>,
    /// IndexTTS2 服务地址
    #[serde(default = "default_indextts_url")]
    pub indextts_api_url: String,

    /// Fish Audio S2 / s2.cpp 服务地址
    #[serde(default = "default_fish_s2_url")]
    pub fish_s2_api_url: String,
    /// Fish Audio S2 默认音色标识
    #[serde(default = "default_fish_s2_voice")]
    pub fish_s2_voice: String,

    /// OpenTTS API 地址
    #[serde(default = "default_opentts_url")]
    pub opentts_api_url: String,
    /// OpenTTS API 密钥
    #[serde(default)]
    pub opentts_api_key: Option<String>,
    /// OpenTTS 模型
    #[serde(default = "default_opentts_model")]
    pub opentts_model: String,
    /// OpenTTS voice
    #[serde(default = "default_opentts_voice")]
    pub opentts_voice: String,

    /// MiniMax TTS API 地址（站点根地址，接口路径 /v1/t2a_v2）
    #[serde(default = "default_minimax_tts_url")]
    pub minimax_tts_api_url: String,
    /// MiniMax TTS API 密钥（复用对话模型供应商时由其覆盖）
    #[serde(default)]
    pub minimax_tts_api_key: Option<String>,
    /// 复用对话模型的 MiniMax 供应商：密钥取 LLM 供应商配置，站点跟随其 base_url
    #[serde(default)]
    pub minimax_tts_reuse_llm: bool,
    /// MiniMax TTS 模型
    #[serde(default = "default_minimax_tts_model")]
    pub minimax_tts_model: String,
    /// MiniMax TTS 默认音色 ID（角色未单独指定时使用）
    #[serde(default = "default_minimax_tts_voice")]
    pub minimax_tts_voice: String,
    /// 语速，取值范围 [0.5, 2]
    #[serde(default = "default_minimax_tts_speed")]
    pub minimax_tts_speed: f32,
    /// 音量，取值范围 (0, 10]
    #[serde(default = "default_minimax_tts_vol")]
    pub minimax_tts_vol: f32,
    /// 音调，取值范围 [-12, 12]
    #[serde(default)]
    pub minimax_tts_pitch: i32,
    /// 情绪：`auto` 跟随对话情绪标签，留空由模型按文本自动匹配，也可填固定情绪
    #[serde(default = "default_minimax_tts_emotion")]
    pub minimax_tts_emotion: String,
    /// 本地复刻音色记录（云端复刻音色首次正式合成后才会出现在查询接口里）
    #[serde(default)]
    pub minimax_tts_voices: Vec<MinimaxVoiceRecord>,

    /// TTS 音频文件格式（wav / mp3 / flac 等）
    #[serde(default = "default_audio_format")]
    pub audio_format: String,
    /// TTS 语音语言（ja / zh / auto）
    #[serde(default = "default_voice_lang")]
    pub voice_lang: String,
    /// CosyVoice 云 API 密钥（空 = 未配置）
    #[serde(default)]
    pub cosyvoice_api_key: Option<String>,
    /// CosyVoice 模型列表（首个为默认模型；现由配置文件维护，无设置页入口）
    #[serde(default = "default_cosyvoice_models")]
    pub cosyvoice_models: Vec<String>,
    /// 本地音色映射记录：云端 voice_id 乱码 → 用户命名等展示信息
    #[serde(default)]
    pub cosyvoice_voices: Vec<CosyVoiceRecord>,
}

/// MiniMax 复刻音色的本地记录（voice_id 为用户自定义；name 为用户命名，用于展示）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MinimaxVoiceRecord {
    pub voice_id: String,
    pub name: String,
    #[serde(default)]
    pub created_at: Option<String>,
}

/// CosyVoice 音色本地映射（voice_id 为云端生成；name 为用户命名，用于展示）。
/// status 为审核状态缓存：注册时写入 "deploying"，轮询/自愈时更新为 "ok"/"undeployed"。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CosyVoiceRecord {
    pub voice_id: String,
    pub name: String,
    pub model: String,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

// ---- 默认值（单一真相源：serde + Default + from_store 均引用这些函数） ----

pub fn default_simple_vits_url() -> String {
    "http://127.0.0.1:23456".into()
}
pub fn default_bv2_url() -> String {
    "http://127.0.0.1:6006".into()
}
pub fn default_gsv_url() -> String {
    "http://127.0.0.1:9880".into()
}
pub fn default_sbv2_url() -> String {
    "http://127.0.0.1:5000".into()
}
pub fn default_sbv2api_url() -> String {
    "http://localhost:3000".into()
}
pub fn default_aivis_url() -> String {
    "https://api.aivis-project.com/v1".into()
}
pub fn default_indextts_url() -> String {
    "http://127.0.0.1:23467/voice/indextts/presets".into()
}
pub fn default_fish_s2_url() -> String {
    "http://127.0.0.1:3030".into()
}
pub fn default_fish_s2_voice() -> String {
    "paimeng".into()
}
pub fn default_opentts_url() -> String {
    "https://api.siliconflow.cn/v1".into()
}
pub fn default_opentts_model() -> String {
    "FunAudioLLM/CosyVoice2-0.5B".into()
}
pub fn default_opentts_voice() -> String {
    "speech:pai:7s86w73x9i:vkgcswgqicskwpdwevri".into()
}
pub fn default_minimax_tts_url() -> String {
    "https://api.minimax.cn".into()
}
pub fn default_minimax_tts_model() -> String {
    "speech-2.8-hd".into()
}
pub fn default_minimax_tts_voice() -> String {
    "male-qn-qingse".into()
}
pub fn default_minimax_tts_speed() -> f32 {
    1.0
}
pub fn default_minimax_tts_vol() -> f32 {
    1.0
}
pub fn default_minimax_tts_emotion() -> String {
    "auto".into()
}
pub fn default_audio_format() -> String {
    "wav".into()
}
pub fn default_voice_lang() -> String {
    "ja".into()
}
pub fn default_cosyvoice_models() -> Vec<String> {
    vec!["cosyvoice-v3.5-flash".to_string()]
}

// ========== Default 实现 ==========

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            simple_vits_api_url: default_simple_vits_url(),
            bv2_api_url: default_bv2_url(),
            gsv_api_url: default_gsv_url(),
            sbv2_api_url: default_sbv2_url(),
            sbv2api_api_url: default_sbv2api_url(),
            aivis_api_url: default_aivis_url(),
            aivis_api_key: None,
            indextts_api_url: default_indextts_url(),
            fish_s2_api_url: default_fish_s2_url(),
            fish_s2_voice: default_fish_s2_voice(),
            opentts_api_url: default_opentts_url(),
            opentts_api_key: None,
            opentts_model: default_opentts_model(),
            opentts_voice: default_opentts_voice(),
            minimax_tts_api_url: default_minimax_tts_url(),
            minimax_tts_api_key: None,
            minimax_tts_reuse_llm: false,
            minimax_tts_model: default_minimax_tts_model(),
            minimax_tts_voice: default_minimax_tts_voice(),
            minimax_tts_speed: default_minimax_tts_speed(),
            minimax_tts_vol: default_minimax_tts_vol(),
            minimax_tts_pitch: 0,
            minimax_tts_emotion: default_minimax_tts_emotion(),
            minimax_tts_voices: Vec::new(),
            audio_format: default_audio_format(),
            voice_lang: default_voice_lang(),
            cosyvoice_api_key: None,
            cosyvoice_models: default_cosyvoice_models(),
            cosyvoice_voices: Vec::new(),
        }
    }
}

// ========== TtsConfig 方法 ==========

impl TtsConfig {
    /// 从 `settings.json` 加载 TTS 配置，缺失项使用默认值。
    pub fn load(app: &AppHandle) -> Self {
        let store = app.store(super::STORE_FILE).ok();
        Self::from_store(store.as_deref())
    }

    /// 从已打开的 store 读取 TTS 配置（避免重复打开 store）。
    pub fn from_store(store: Option<&tauri_plugin_store::Store<tauri::Wry>>) -> Self {
        let get_string = |key: &str, default: &str| -> String {
            store
                .and_then(|s| s.get(key))
                .and_then(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| default.to_string())
        };

        let get_array = |key: &str, default: Vec<String>| -> Vec<String> {
            store
                .and_then(|s| s.get(key))
                .and_then(|v| match v {
                    Value::Array(items) => Some(
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect(),
                    ),
                    _ => None,
                })
                .unwrap_or(default)
        };

        let get_bool = |key: &str, default: bool| -> bool {
            store
                .and_then(|s| s.get(key))
                .and_then(|v| match v {
                    Value::Bool(flag) => Some(flag),
                    Value::String(s) => match s.trim() {
                        "true" => Some(true),
                        "false" => Some(false),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap_or(default)
        };

        let get_f32 = |key: &str, default: f32| -> f32 {
            store
                .and_then(|s| s.get(key))
                .and_then(|v| match v {
                    Value::Number(n) => n.as_f64().map(|n| n as f32),
                    Value::String(s) => s.trim().parse::<f32>().ok(),
                    _ => None,
                })
                .unwrap_or(default)
        };

        let mut config = Self {
            simple_vits_api_url: get_string(keys::SIMPLE_VITS_API_URL, &default_simple_vits_url()),
            bv2_api_url: get_string(keys::BV2_API_URL, &default_bv2_url()),
            gsv_api_url: get_string(keys::GSV_API_URL, &default_gsv_url()),
            sbv2_api_url: get_string(keys::SBV2_API_URL, &default_sbv2_url()),
            sbv2api_api_url: get_string(keys::SBV2API_API_URL, &default_sbv2api_url()),
            aivis_api_url: get_string(keys::AIVIS_API_URL, &default_aivis_url()),
            aivis_api_key: {
                let s = get_string(keys::AIVIS_API_KEY, "");
                if s.is_empty() { None } else { Some(s) }
            },
            indextts_api_url: get_string(keys::INDEXTTS_API_URL, &default_indextts_url()),
            fish_s2_api_url: get_string(keys::FISH_S2_API_URL, &default_fish_s2_url()),
            fish_s2_voice: get_string(keys::FISH_S2_VOICE, &default_fish_s2_voice()),
            opentts_api_url: get_string(keys::OPENTTS_API_URL, &default_opentts_url()),
            opentts_api_key: {
                let s = get_string(keys::OPENTTS_API_KEY, "");
                if s.is_empty() { None } else { Some(s) }
            },
            opentts_model: get_string(keys::OPENTTS_MODEL, &default_opentts_model()),
            opentts_voice: get_string(keys::OPENTTS_VOICE, &default_opentts_voice()),
            minimax_tts_api_url: get_string(keys::MINIMAX_TTS_API_URL, &default_minimax_tts_url()),
            minimax_tts_api_key: {
                let s = get_string(keys::MINIMAX_TTS_API_KEY, "");
                if s.is_empty() { None } else { Some(s) }
            },
            minimax_tts_reuse_llm: get_bool(keys::MINIMAX_TTS_REUSE_LLM, false),
            minimax_tts_model: get_string(keys::MINIMAX_TTS_MODEL, &default_minimax_tts_model()),
            minimax_tts_voice: get_string(keys::MINIMAX_TTS_VOICE, &default_minimax_tts_voice()),
            minimax_tts_speed: get_f32(keys::MINIMAX_TTS_SPEED, default_minimax_tts_speed()),
            minimax_tts_vol: get_f32(keys::MINIMAX_TTS_VOL, default_minimax_tts_vol()),
            minimax_tts_pitch: get_f32(keys::MINIMAX_TTS_PITCH, 0.0) as i32,
            minimax_tts_emotion: get_string(
                keys::MINIMAX_TTS_EMOTION,
                &default_minimax_tts_emotion(),
            ),
            minimax_tts_voices: {
                let v = store.and_then(|s| s.get(keys::MINIMAX_TTS_VOICES));
                v.and_then(|value| serde_json::from_value::<Vec<MinimaxVoiceRecord>>(value).ok())
                    .unwrap_or_default()
            },
            audio_format: get_string(keys::TTS_AUDIO_FORMAT, &default_audio_format()),
            voice_lang: get_string(keys::VOICE_LANG, &default_voice_lang()),
            cosyvoice_api_key: {
                let s = get_string(keys::COSYVOICE_API_KEY, "");
                if s.is_empty() { None } else { Some(s) }
            },
            cosyvoice_models: get_array(keys::COSYVOICE_MODELS, default_cosyvoice_models()),
            cosyvoice_voices: {
                let v = store.and_then(|s| s.get(keys::COSYVOICE_VOICES));
                v.and_then(|value| serde_json::from_value::<Vec<CosyVoiceRecord>>(value).ok())
                    .unwrap_or_default()
            },
        };
        config.apply_llm_reuse(store);
        config
    }

    /// 复用对话模型的 MiniMax 供应商：密钥取 LLM 供应商配置，站点跟随其 base_url。
    ///
    /// 优先取「对话模型」角色指向的 MiniMax 供应商；它不是 MiniMax 时，取第一个填了密钥的
    /// MiniMax 供应商。base_url 取不到站点时保留 TTS 自己的接口地址。
    fn apply_llm_reuse(&mut self, store: Option<&tauri_plugin_store::Store<tauri::Wry>>) {
        if !self.minimax_tts_reuse_llm {
            return;
        }
        let Some(store) = store else {
            return;
        };
        let Some(Value::Array(providers)) = store.get(keys::LLM_PROVIDERS) else {
            tracing::warn!("MiniMax TTS 复用对话模型供应商失败：未找到大模型供应商配置");
            return;
        };
        let chat_id = store
            .get(keys::LLM_CHAT_PROVIDER_ID)
            .and_then(|value| value.as_str().map(str::to_string));
        let pick = |entry: &Value| -> Option<(String, String)> {
            if !entry
                .get("provider")?
                .as_str()?
                .eq_ignore_ascii_case("minimax")
            {
                return None;
            }
            let key = entry.get("api_key")?.as_str()?.trim();
            if key.is_empty() {
                return None;
            }
            let base_url = entry.get("base_url").and_then(Value::as_str).unwrap_or("");
            Some((key.to_string(), base_url.trim().to_string()))
        };
        let chosen = chat_id
            .as_deref()
            .and_then(|id| {
                providers
                    .iter()
                    .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
            })
            .and_then(pick)
            .or_else(|| providers.iter().filter_map(pick).next());
        let Some((api_key, base_url)) = chosen else {
            tracing::warn!("MiniMax TTS 复用对话模型供应商失败：没有填写密钥的 MiniMax 供应商");
            return;
        };
        self.minimax_tts_api_key = Some(api_key);
        if let Some(origin) = site_origin(&base_url) {
            self.minimax_tts_api_url = origin;
        }
    }
}

/// 取 URL 的 `scheme://host[:port]` 部分。
fn site_origin(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let scheme_end = trimmed.find("://")? + 3;
    let rest = &trimmed[scheme_end..];
    let host_end = rest.find('/').unwrap_or(rest.len());
    if host_end == 0 {
        return None;
    }
    Some(trimmed[..scheme_end + host_end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_origin_keeps_scheme_and_host() {
        assert_eq!(
            site_origin("https://api.minimaxi.com/anthropic/v1/").as_deref(),
            Some("https://api.minimaxi.com")
        );
        assert_eq!(
            site_origin("http://127.0.0.1:8080").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(site_origin(""), None);
        assert_eq!(site_origin("https:///v1"), None);
        assert_eq!(site_origin("api.minimax.cn/v1"), None);
    }
}
