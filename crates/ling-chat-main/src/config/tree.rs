//! 构建前端"高级设置"页面所需的完整配置树。
//!
//! 设计原则：`read_setting()` 的默认值均从对应配置结构体的 `Default` 实现中获取，
//! 确保 UI 显示的默认值与运行时默认值一致。

use serde_json::Value as JsonValue;
use std::collections::BTreeMap;
use tauri::AppHandle;

use super::app_config::AppConfig;
use super::keys;
use super::proactive::ProactiveConfig;
use super::tts::TtsConfig;
use super::types::{Category, ConfigSetting, ConfigTree, Subcategory};

// ========== 辅助函数 ==========

fn read_setting(app: &AppHandle, key: &str, default: &str) -> String {
    super::settings_store(app)
        .ok()
        .and_then(|store| {
            store.get(key).map(|v| match v {
                JsonValue::String(s) => s.clone(),
                JsonValue::Bool(b) => b.to_string(),
                JsonValue::Number(n) => n.to_string(),
                _ => default.to_string(),
            })
        })
        .unwrap_or_else(|| default.to_string())
}

/// 构建前端"高级设置"页面所需的完整配置树。
/// 分类对标 Python .env 的逻辑分组。
pub fn build_config_tree(app: &AppHandle) -> ConfigTree {
    let app_defaults = AppConfig::default();
    let tts_defaults = TtsConfig::default();
    let proactive_defaults = ProactiveConfig::default();

    let mut tree = BTreeMap::new();

    // ===== LLM 配置 =====
    {
        let mut llm_subs = BTreeMap::new();

        llm_subs.insert(
            "高级选项".to_string(),
            Subcategory {
                description: "调优 AI 对话行为的高级参数".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::LLM_OUTPUT_SEC_LANG.to_string(),
                        value: read_setting(
                            app,
                            keys::LLM_OUTPUT_SEC_LANG,
                            &app_defaults.llm_output_sec_lang.to_string(),
                        ),
                        description:
                            "是否允许输出第二语言（关闭后仅输出中文）"
                                .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::CONSUMERS.to_string(),
                        value: read_setting(
                            app,
                            keys::CONSUMERS,
                            &app_defaults.consumers.to_string(),
                        ),
                        description: "并发消费者数量（增大可加速流式输出，默认 3）"
                            .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LLM_TIMEOUT_SECS.to_string(),
                        value: read_setting(
                            app,
                            keys::LLM_TIMEOUT_SECS,
                            &app_defaults.llm_timeout_secs.to_string(),
                        ),
                        description:
                            "LLM 请求空闲超时（秒）— 首次响应及流式相邻事件最长等待时间（10–3600）"
                                .to_string(),
                        setting_type: "number".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LLM_NO_EMOTION_LIMIT.to_string(),
                        value: read_setting(
                            app,
                            keys::LLM_NO_EMOTION_LIMIT,
                            &app_defaults.no_emotion_limit_prompt.to_string(),
                        ),
                        description:
                            "解除 emotion 数量限制（可能增加 token 消耗）"
                                .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LLM_AUTO_COMPRESS_IMAGE.to_string(),
                        value: read_setting(
                            app,
                            keys::LLM_AUTO_COMPRESS_IMAGE,
                            &app_defaults.auto_compress_image.to_string(),
                        ),
                        description: "图片超过端点大小限制（32 MiB / 单边 8192px）时自动压缩后再发送，作用于所有携带图片的 LLM 请求；关闭后不再做该检查，超限图片按原样直发、可能被服务端拒绝"
                            .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LLM_PROMPT_CACHE_KEY.to_string(),
                        value: read_setting(
                            app,
                            keys::LLM_PROMPT_CACHE_KEY,
                            &app_defaults.prompt_cache_key.to_string(),
                        ),
                        description: "在对话请求体注入 prompt_cache_key（值为当前存档 ID，形如 save-12），用于网关侧提示缓存分组；关闭则不发送该字段，避免严格校验的兼容端点因未知字段返回 400。未载入存档时不发送"
                            .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LLM_SESSION_HEADER.to_string(),
                        value: read_setting(
                            app,
                            keys::LLM_SESSION_HEADER,
                            &app_defaults.session_header.to_string(),
                        ),
                        description: "在对话请求头注入 X-Session-ID（值与 prompt_cache_key 相同），用于网关侧会话亲和路由，把同一对话的请求送到同一台机器；与上一项配合才能完整命中缓存。只作用于主对话链路"
                            .to_string(),
                        setting_type: "bool".to_string(),
                    },
                ],
            },
        );

        tree.insert(
            "LLM 配置".to_string(),
            Category {
                subcategories: llm_subs,
            },
        );
    }

    // ===== 翻译配置 =====
    {
        let mut trans_subs = BTreeMap::new();

        trans_subs.insert(
            "功能选项".to_string(),
            Subcategory {
                description: "翻译功能的开关与行为控制".to_string(),
                settings: vec![ConfigSetting {
                    key: keys::TRANSLATE_ENABLE.to_string(),
                    value: read_setting(
                        app,
                        keys::TRANSLATE_ENABLE,
                        &app_defaults.enable_translate.to_string(),
                    ),
                    description: "启用 AI 翻译（将中文对话翻译为第二语言）".to_string(),
                    setting_type: "bool".to_string(),
                }],
            },
        );

        tree.insert(
            "翻译配置".to_string(),
            Category {
                subcategories: trans_subs,
            },
        );
    }

    // ===== 功能设置 =====
    {
        let mut feat_subs = BTreeMap::new();

        // 对话增强
        feat_subs.insert(
            "对话增强".to_string(),
            Subcategory {
                description: "这里可以设置情感分类器、天气与自动切换相关功能".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::ENABLE_EMOTION_CLASSIFIER.to_string(),
                        value: read_setting(
                            app,
                            keys::ENABLE_EMOTION_CLASSIFIER,
                            &app_defaults.enable_emotion_classifier.to_string(),
                        ),
                        description: "启用情感分类器（ONNX 模型，用于自动标注对话 emotion）".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::WEATHER_CITY.to_string(),
                        value: read_setting(app, keys::WEATHER_CITY, &app_defaults.weather_city),
                        description: "天气查询的手动城市（填写后 AI 即可感知该城市的实时天气并联动换装/场景/特效）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::WEATHER_FIRST_TALK.to_string(),
                        value: read_setting(
                            app,
                            keys::WEATHER_FIRST_TALK,
                            &app_defaults.weather_first_talk.to_string(),
                        ),
                        description: "今日首次对话时注入一条天气提醒（默认关闭；关闭时天气完全由 AI 按需调用 query_weather 感知；剧本模式与编辑器试玩从不触发）".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::WEATHER_AUTO_SYNC.to_string(),
                        value: read_setting(
                            app,
                            keys::WEATHER_AUTO_SYNC,
                            &app_defaults.weather_auto_sync.to_string(),
                        ),
                        description: "WEATHER_AUTO_SYNC — 自动同步现实天气到天气特效层（需配置 WEATHER_CITY；设置页手动或 AI 工具切换天气特效时自动关闭）".to_string(),
                        setting_type: "bool".to_string(),
                    },
                ],
            },
        );

        // 自动存档
        feat_subs.insert(
            "自动存档".to_string(),
            Subcategory {
                description: "自动存档的开关与写入间隔；间隔改动即时生效，无需重启".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::AUTO_SAVE_ENABLED.to_string(),
                        value: read_setting(
                            app,
                            keys::AUTO_SAVE_ENABLED,
                            &app_defaults.auto_save_enabled.to_string(),
                        ),
                        description: "是否启用自动存档（关闭后定时与退出存档均不再写入）"
                            .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::AUTO_SAVE_INTERVAL_SECS.to_string(),
                        value: read_setting(
                            app,
                            keys::AUTO_SAVE_INTERVAL_SECS,
                            &app_defaults.auto_save_interval_secs.to_string(),
                        ),
                        description: "自动存档间隔（秒，30–3600，默认 300，改后即时生效）"
                            .to_string(),
                        setting_type: "number".to_string(),
                    },
                ],
            },
        );

        // 记忆系统
        feat_subs.insert(
            "记忆系统".to_string(),
            Subcategory {
                description: "设定永久记忆效果；摘要压缩设置需重启，历史检索开关与超时设置保存后即时生效".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::MEMORY_RAG_ENABLED.to_string(),
                        value: read_setting(app, keys::MEMORY_RAG_ENABLED, &app_defaults.memory_rag_enabled.to_string()),
                        description: "自动回忆与历史记忆检索（立即生效，关闭后仍保留原有摘要与笔记）".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_RAG_TIMEOUT_MS.to_string(),
                        value: read_setting(app, keys::MEMORY_RAG_TIMEOUT_MS, &app_defaults.memory_rag_timeout_ms.to_string()),
                        description: "记忆检索等待上限（100–10000 毫秒，默认 2000；超时继续普通聊天）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::USE_PERSISTENT_MEMORY.to_string(),
                        value: read_setting(
                            app,
                            keys::USE_PERSISTENT_MEMORY,
                            &app_defaults.use_persistent_memory.to_string(),
                        ),
                        description:
                            "开启后记忆会自动压缩，减少 token 消耗"
                                .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_UPDATE_INTERVAL.to_string(),
                        value: read_setting(
                            app,
                            keys::MEMORY_UPDATE_INTERVAL,
                            &app_defaults.memory_update_interval.to_string(),
                        ),
                        description: "触发记忆摘要的可见台词数（1–10000，默认 250，重启生效）"
                            .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_RECENT_WINDOW.to_string(),
                        value: read_setting(
                            app,
                            keys::MEMORY_RECENT_WINDOW,
                            &app_defaults.memory_recent_window.to_string(),
                        ),
                        description: "压缩后保留的该角色最近可见台词数（0–10000，默认 30，重启生效）"
                            .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_INJECT_CONTINUE_USER.to_string(),
                        value: read_setting(
                            app,
                            keys::MEMORY_INJECT_CONTINUE_USER,
                            &app_defaults.memory_inject_continue_user.to_string(),
                        ),
                        description: "上下文窗口内没有玩家（user）消息时（工具调用挤满窗口等情况），裁切到下一条 assistant 并在其前面注入一条 user「继续」，兼容要求首条消息为 user 的 provider（如 Gemini）；关闭则只裁切、不注入（重启生效）"
                            .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_SHORT_TERM_MAX_CHARS.to_string(),
                        value: read_setting(
                            app,
                            keys::MEMORY_SHORT_TERM_MAX_CHARS,
                            &app_defaults.memory_short_term_max_chars.to_string(),
                        ),
                        description:
                            "近期回顾语义压缩目标（字符数，默认 500，0 不限制；不会直接截断）"
                                .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_LONG_TERM_MAX_CHARS.to_string(),
                        value: read_setting(
                            app,
                            keys::MEMORY_LONG_TERM_MAX_CHARS,
                            &app_defaults.memory_long_term_max_chars.to_string(),
                        ),
                        description:
                            "长期经历语义压缩目标（字符数，默认 2000，0 不限制；不会直接截断）"
                                .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_USER_INFO_MAX_CHARS.to_string(),
                        value: read_setting(
                            app,
                            keys::MEMORY_USER_INFO_MAX_CHARS,
                            &app_defaults.memory_user_info_max_chars.to_string(),
                        ),
                        description:
                            "玩家资料语义压缩目标（字符数，默认 800，0 不限制；不会直接截断）"
                                .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MEMORY_PROMISES_MAX_CHARS.to_string(),
                        value: read_setting(
                            app,
                            keys::MEMORY_PROMISES_MAX_CHARS,
                            &app_defaults.memory_promises_max_chars.to_string(),
                        ),
                        description:
                            "重要约定语义压缩目标（字符数，默认 800，0 不限制；不会直接截断）"
                                .to_string(),
                        setting_type: "text".to_string(),
                    },
                ],
            },
        );

        // 界面与显示
        feat_subs.insert(
            "界面与显示".to_string(),
            Subcategory {
                description: "界面外观与启动行为等显示相关设置".to_string(),
                settings: vec![ConfigSetting {
                    key: keys::DISABLE_SPLASH_ANIMATION.to_string(),
                    value: read_setting(
                        app,
                        keys::DISABLE_SPLASH_ANIMATION,
                        &app_defaults.disable_splash_animation.to_string(),
                    ),
                    description: "关闭首次启动的开屏动画（猫爪加载动画）".to_string(),
                    setting_type: "bool".to_string(),
                }],
            },
        );

        tree.insert(
            "功能设置".to_string(),
            Category {
                subcategories: feat_subs,
            },
        );
    }

    // ===== TTS 配置 =====
    {
        let mut tts_subs = BTreeMap::new();

        tts_subs.insert(
            "适配器 URL".to_string(),
            Subcategory {
                description: "各个 TTS 后端的 API 地址，对应原环境变量 SIMPLE_VITS_API_URL / STYLE_BERT_VITS2_URL 等".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::SIMPLE_VITS_API_URL.to_string(),
                        value: read_setting(app, keys::SIMPLE_VITS_API_URL, &tts_defaults.simple_vits_api_url),
                        description: "Simple-Vits-API 地址（VITS 适配器）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::BV2_API_URL.to_string(),
                        value: read_setting(app, keys::BV2_API_URL, &tts_defaults.bv2_api_url),
                        description: "Simple-Vits-API 地址（Bert-Vits2 适配器）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::GSV_API_URL.to_string(),
                        value: read_setting(app, keys::GSV_API_URL, &tts_defaults.gsv_api_url),
                        description: "GPT-SoVITS API 地址".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::SBV2_API_URL.to_string(),
                        value: read_setting(app, keys::SBV2_API_URL, &tts_defaults.sbv2_api_url),
                        description: "Style-Bert-Vits2 本地服务地址".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::SBV2API_API_URL.to_string(),
                        value: read_setting(app, keys::SBV2API_API_URL, &tts_defaults.sbv2api_api_url),
                        description: "SBV2 API 服务地址".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::AIVIS_API_URL.to_string(),
                        value: read_setting(app, keys::AIVIS_API_URL, &tts_defaults.aivis_api_url),
                        description: "AIVIS 云 API 地址".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::AIVIS_API_KEY.to_string(),
                        value: read_setting(app, keys::AIVIS_API_KEY, ""),
                        description: "AIVIS API 密钥（原环境变量 AIVIS_API_KRY）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::INDEXTTS_API_URL.to_string(),
                        value: read_setting(app, keys::INDEXTTS_API_URL, &tts_defaults.indextts_api_url),
                        description: "IndexTTS2 API 地址".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::FISH_S2_API_URL.to_string(),
                        value: read_setting(app, keys::FISH_S2_API_URL, &tts_defaults.fish_s2_api_url),
                        description: "Fish S2 API 地址".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::FISH_S2_VOICE.to_string(),
                        value: read_setting(app, keys::FISH_S2_VOICE, &tts_defaults.fish_s2_voice),
                        description: "Fish S2 默认音色标识".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::OPENTTS_API_URL.to_string(),
                        value: read_setting(app, keys::OPENTTS_API_URL, &tts_defaults.opentts_api_url),
                        description: "OpenTTS API 地址（硅基流动）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::OPENTTS_API_KEY.to_string(),
                        value: read_setting(app, keys::OPENTTS_API_KEY, ""),
                        description: "OpenTTS API 密钥".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::OPENTTS_MODEL.to_string(),
                        value: read_setting(app, keys::OPENTTS_MODEL, &tts_defaults.opentts_model),
                        description: "OpenTTS 模型名称".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::OPENTTS_VOICE.to_string(),
                        value: read_setting(app, keys::OPENTTS_VOICE, &tts_defaults.opentts_voice),
                        description: "OpenTTS voice / 音色标识".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_REUSE_LLM.to_string(),
                        value: read_setting(
                            app,
                            keys::MINIMAX_TTS_REUSE_LLM,
                            &tts_defaults.minimax_tts_reuse_llm.to_string(),
                        ),
                        description: "MiniMax TTS 复用对话模型的 MiniMax 供应商（密钥与站点取自大模型供应商配置）"
                            .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_API_URL.to_string(),
                        value: read_setting(
                            app,
                            keys::MINIMAX_TTS_API_URL,
                            &tts_defaults.minimax_tts_api_url,
                        ),
                        description: "MiniMax TTS API 地址（复用供应商时跟随其站点）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_API_KEY.to_string(),
                        value: read_setting(app, keys::MINIMAX_TTS_API_KEY, ""),
                        description: "MiniMax TTS API 密钥（开启复用后不生效）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_MODEL.to_string(),
                        value: read_setting(
                            app,
                            keys::MINIMAX_TTS_MODEL,
                            &tts_defaults.minimax_tts_model,
                        ),
                        description: "MiniMax TTS 模型（speech-2.8-hd / speech-2.8-turbo / speech-2.6-hd / speech-2.6-turbo / speech-02-hd / speech-02-turbo / speech-01-hd / speech-01-turbo）"
                            .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_VOICE.to_string(),
                        value: read_setting(
                            app,
                            keys::MINIMAX_TTS_VOICE,
                            &tts_defaults.minimax_tts_voice,
                        ),
                        description: "MiniMax TTS 默认音色 ID（角色未单独指定时使用）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_SPEED.to_string(),
                        value: read_setting(
                            app,
                            keys::MINIMAX_TTS_SPEED,
                            &tts_defaults.minimax_tts_speed.to_string(),
                        ),
                        description: "MiniMax TTS 语速（0.5–2，默认 1）".to_string(),
                        setting_type: "number".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_VOL.to_string(),
                        value: read_setting(
                            app,
                            keys::MINIMAX_TTS_VOL,
                            &tts_defaults.minimax_tts_vol.to_string(),
                        ),
                        description: "MiniMax TTS 音量（0–10，默认 1）".to_string(),
                        setting_type: "number".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_PITCH.to_string(),
                        value: read_setting(
                            app,
                            keys::MINIMAX_TTS_PITCH,
                            &tts_defaults.minimax_tts_pitch.to_string(),
                        ),
                        description: "MiniMax TTS 音调（-12–12，默认 0）".to_string(),
                        setting_type: "number".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MINIMAX_TTS_EMOTION.to_string(),
                        value: read_setting(app, keys::MINIMAX_TTS_EMOTION, ""),
                        description: "MiniMax TTS 情绪（auto 跟随对话情绪标签；留空由模型按文本自动匹配；也可填 happy / sad / angry / fearful / disgusted / surprised / calm，fluent 与 whisper 仅 speech-2.6 系列）"
                            .to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::COSYVOICE_API_KEY.to_string(),
                        value: read_setting(app, keys::COSYVOICE_API_KEY, ""),
                        description: "CosyVoice 云 API 密钥（语音克隆）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::COSYVOICE_MODELS.to_string(),
                        value: read_setting(app, keys::COSYVOICE_MODELS, ""),
                        description: "CosyVoice 模型列表（JSON 数组）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::COSYVOICE_VOICES.to_string(),
                        value: read_setting(app, keys::COSYVOICE_VOICES, ""),
                        description: "CosyVoice 音色映射（JSON 数组）".to_string(),
                        setting_type: "text".to_string(),
                    },
                ],
            },
        );

        tts_subs.insert(
            "音频参数".to_string(),
            Subcategory {
                description:
                    "TTS 音频输出格式与语言设置，对应原环境变量 TTS_AUDIO_FORMAT / VOICE_LANG"
                        .to_string(),
                settings: vec![ConfigSetting {
                    key: keys::TTS_AUDIO_FORMAT.to_string(),
                    value: read_setting(app, keys::TTS_AUDIO_FORMAT, &tts_defaults.audio_format),
                    description: "音频文件格式（wav / mp3 / flac / ogg 等）".to_string(),
                    setting_type: "text".to_string(),
                }],
            },
        );

        tree.insert(
            "TTS 配置".to_string(),
            Category {
                subcategories: tts_subs,
            },
        );
    }

    // ===== 创意工坊 =====
    {
        let mut workshop_subs = BTreeMap::new();

        workshop_subs.insert(
            "GitHub Token".to_string(),
            Subcategory {
                description: "配置 GitHub Personal Access Token 以获取准确的 Discussion upvote 热度排序（可选）".to_string(),
                settings: vec![ConfigSetting {
                    key: keys::GITHUB_TOKEN.to_string(),
                    value: read_setting(app, keys::GITHUB_TOKEN, ""),
                    description: "填入你的 GitHub Token（无需任何权限，仅用于调用 GraphQL API）。留空使用 REST API，无法获取独立 upvote 数（会用 👍 表情数代替）。Token 创建地址：https://github.com/settings/tokens".to_string(),
                    setting_type: "text".to_string(),
                }],
            },
        );

        tree.insert(
            "创意工坊".to_string(),
            Category {
                subcategories: workshop_subs,
            },
        );
    }

    // ===== 日志配置 =====
    // 注意：日志默认值不在 AppConfig 中，由 lib.rs 直接读取，因此此处使用字面量。
    {
        let mut log_subs = BTreeMap::new();

        log_subs.insert(
            "基础设置".to_string(),
            Subcategory {
                description: "程序运行时文件日志的相关设置".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::LOG_ENABLE.to_string(),
                        value: read_setting(app, keys::LOG_ENABLE, "true"),
                        description: "是否将运行日志写入文件（位于 data/log/app/ 目录）"
                            .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LOG_RETENTION_DAYS.to_string(),
                        value: read_setting(app, keys::LOG_RETENTION_DAYS, "10"),
                        description: "日志文件保留天数，超过的旧文件在启动时自动清理".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LOG_LLM_CALL_LOG.to_string(),
                        value: read_setting(app, keys::LOG_LLM_CALL_LOG, "false"),
                        description:
                            "把每次 LLM 调用的请求与回复合并记录到 data/log/llm/（流式与非流式都记，超过一天的自动清理，保存后即时生效，默认关闭）"
                                .to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::LOG_GENAI_DEBUG.to_string(),
                        value: read_setting(app, keys::LOG_GENAI_DEBUG, "false"),
                        description:
                            "开启 genai SDK 的调试日志（含请求/响应细节，保存后即时生效，默认关闭）"
                                .to_string(),
                        setting_type: "bool".to_string(),
                    },
                ],
            },
        );

        tree.insert(
            "日志配置".to_string(),
            Category {
                subcategories: log_subs,
            },
        );
    }

    // ===== 主动对话配置 =====
    {
        let mut proactive_subs = BTreeMap::new();

        // 核心开关
        proactive_subs.insert(
            "基础开关".to_string(),
            Subcategory {
                description: "主动对话功能的核心开关与触发频率设置".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::ENABLE_PROACTIVE_SYSTEM.to_string(),
                        value: read_setting(
                            app,
                            keys::ENABLE_PROACTIVE_SYSTEM,
                            &proactive_defaults.enable_proactive_system.to_string(),
                        ),
                        description: "是否启用主动对话系统".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::MAX_PROACTIVE_TIMES.to_string(),
                        value: read_setting(
                            app,
                            keys::MAX_PROACTIVE_TIMES,
                            &proactive_defaults.max_proactive_times.to_string(),
                        ),
                        description: "在用户响应之前，能主动对话的次数".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::PROACTIVE_EXPECTED_INTERVAL_MINUTES.to_string(),
                        value: read_setting(
                            app,
                            keys::PROACTIVE_EXPECTED_INTERVAL_MINUTES,
                            &proactive_defaults.expected_interval_minutes.to_string(),
                        ),
                        description: "两次主动搭话之间的期望间隔（分钟，1–60）：数值越小越频繁，\
                                      程序据此反推每轮兴趣值的增长随机范围"
                            .to_string(),
                        setting_type: "number".to_string(),
                    },
                ],
            },
        );

        // 视觉感知配置（视觉模型本身在「高级设置 → 大模型管理」中以角色形式配置）
        proactive_subs.insert(
            "视觉感知设置".to_string(),
            Subcategory {
                description: "主动对话时的桌面视觉感知开关与触发权重，视觉模型在大模型管理中配置"
                    .to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::ENABLE_VISUAL_PRECEPTION.to_string(),
                        value: read_setting(
                            app,
                            keys::ENABLE_VISUAL_PRECEPTION,
                            &proactive_defaults.enable_visual_perception.to_string(),
                        ),
                        description: "是否允许主动视觉感知桌面画面（偷看屏幕）".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::SCREEN_WEIGHT.to_string(),
                        value: read_setting(
                            app,
                            keys::SCREEN_WEIGHT,
                            &proactive_defaults.screen_weight.to_string(),
                        ),
                        description: "视觉模式触发权重（越大越容易偷看屏幕聊天，默认 30）"
                            .to_string(),
                        setting_type: "text".to_string(),
                    },
                ],
            },
        );

        // 感知与话题配置
        proactive_subs.insert(
            "感知与话题配置".to_string(),
            Subcategory {
                description: "日程、TODO与随机对话的权重及开关配置".to_string(),
                settings: vec![
                    ConfigSetting {
                        key: keys::ENABLE_TOPIC_CREATER.to_string(),
                        value: read_setting(
                            app,
                            keys::ENABLE_TOPIC_CREATER,
                            &proactive_defaults.enable_topic_creator.to_string(),
                        ),
                        description: "允许自主寻找并开启新话题".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::TOPIC_WEIGHT.to_string(),
                        value: read_setting(
                            app,
                            keys::TOPIC_WEIGHT,
                            &proactive_defaults.topic_weight.to_string(),
                        ),
                        description: "随机话题触发权重（默认 60）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::ENABLE_TODO_PRECEPTION.to_string(),
                        value: read_setting(
                            app,
                            keys::ENABLE_TODO_PRECEPTION,
                            &proactive_defaults.enable_todo_perception.to_string(),
                        ),
                        description: "允许在闲暇时自动读取未完成 TODO 并温和提醒".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::TODO_WEIGHT.to_string(),
                        value: read_setting(
                            app,
                            keys::TODO_WEIGHT,
                            &proactive_defaults.todo_weight.to_string(),
                        ),
                        description: "TODO 提醒触发权重（默认 10）".to_string(),
                        setting_type: "text".to_string(),
                    },
                    ConfigSetting {
                        key: keys::ENABLE_SCHEDULE_REMINDER.to_string(),
                        value: read_setting(
                            app,
                            keys::ENABLE_SCHEDULE_REMINDER,
                            &proactive_defaults.enable_schedule_reminder.to_string(),
                        ),
                        description: "启用强日程日程报时弹窗提醒".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::ENABLE_IMPORTANT_DAY_REMINDER.to_string(),
                        value: read_setting(
                            app,
                            keys::ENABLE_IMPORTANT_DAY_REMINDER,
                            &proactive_defaults.enable_important_day_reminder.to_string(),
                        ),
                        description: "启用重要节日与特殊日子暖心提醒".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::FORCE_SCHEDULE_REMINDER.to_string(),
                        value: read_setting(
                            app,
                            keys::FORCE_SCHEDULE_REMINDER,
                            &proactive_defaults.force_schedule_reminder.to_string(),
                        ),
                        description: "日程到点时无视主动对话总开关，强制提醒".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::FORCE_TODO_REMINDER.to_string(),
                        value: read_setting(
                            app,
                            keys::FORCE_TODO_REMINDER,
                            &proactive_defaults.force_todo_reminder.to_string(),
                        ),
                        description: "待办截止提醒无视主动对话总开关，强制提醒".to_string(),
                        setting_type: "bool".to_string(),
                    },
                    ConfigSetting {
                        key: keys::TODO_REMINDER_STYLE.to_string(),
                        value: read_setting(
                            app,
                            keys::TODO_REMINDER_STYLE,
                            &proactive_defaults.todo_reminder_style,
                        ),
                        description: "待办截止提醒的方式：role 角色提醒 / toast 弹窗消息提醒"
                            .to_string(),
                        setting_type: "text".to_string(),
                    },
                ],
            },
        );

        tree.insert(
            "主动对话配置".to_string(),
            Category {
                subcategories: proactive_subs,
            },
        );
    }

    // ===== 好感度 =====
    {
        let mut affection_subs = BTreeMap::new();

        affection_subs.insert(
            "通用".to_string(),
            Subcategory {
                description: "好感度系统选项（保存后立即生效）".to_string(),
                settings: vec![ConfigSetting {
                    key: keys::AFFECTION_ENABLED.to_string(),
                    value: read_setting(app, keys::AFFECTION_ENABLED, "true"),
                    description:
                        "好感度系统总开关（关闭后上帝 Agent 立即停止评估情感、不写情感状态旁白，好感度面板隐藏）"
                            .to_string(),
                    setting_type: "bool".to_string(),
                }],
            },
        );

        tree.insert(
            "好感度".to_string(),
            Category {
                subcategories: affection_subs,
            },
        );
    }

    tree
}
