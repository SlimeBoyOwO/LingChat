//! MiniMax TTS 相关 Tauri commands。

use std::sync::OnceLock;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio::sync::Mutex as AsyncMutex;

use crate::ai_service::tts::adapters::minimax_tts::{self, MinimaxTtsAdapter};
use crate::ai_service::tts::provider::TtsAdapter;
use crate::config::keys;
use crate::config::tts::{MinimaxVoiceRecord, TtsConfig};

/// 串行化 `MINIMAX_TTS_VOICES` 的读-改-写（整数组覆写 settings.json）。
static VOICES_LOCK: OnceLock<AsyncMutex<()>> = OnceLock::new();
fn voices_lock() -> &'static AsyncMutex<()> {
    VOICES_LOCK.get_or_init(|| AsyncMutex::new(()))
}

/// 复刻试听文本上限（接口限制 1000 字符以内）。
const MAX_CLONE_TEXT_CHARS: usize = 1000;
/// 试听文本上限，与角色语音试听一致。
const MAX_PREVIEW_TEXT_CHARS: usize = 500;

#[derive(Debug, Clone, Serialize)]
pub struct MinimaxTtsConfig {
    pub api_key_configured: bool,
    pub reuse_llm: bool,
    pub api_url: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimaxVoiceView {
    pub voice_id: String,
    pub name: String,
    /// system / voice_cloning / voice_generation
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimaxTtsProgress {
    pub phase: String,
}

/// 读取 TTS 配置并要求密钥可用（复用对话模型供应商时已在 `from_store` 里解析）。
fn config_with_key(app: &AppHandle) -> Result<(TtsConfig, String)> {
    let store = crate::config::settings_store(app)?;
    let cfg = TtsConfig::from_store(Some(&store));
    let key = cfg.minimax_tts_api_key.clone().unwrap_or_default();
    if key.trim().is_empty() {
        return Err(anyhow::anyhow!(
            "MiniMax TTS 密钥未配置：请在 TTS 设置中填写，或开启复用对话模型的 MiniMax 供应商"
        ));
    }
    Ok((cfg, key))
}

fn read_records(app: &AppHandle) -> Vec<MinimaxVoiceRecord> {
    TtsConfig::load(app).minimax_tts_voices
}

fn write_records(app: &AppHandle, records: Vec<MinimaxVoiceRecord>) -> Result<()> {
    let store = crate::config::settings_store(app)?;
    store.set(keys::MINIMAX_TTS_VOICES, serde_json::json!(records));
    store.save()?;
    Ok(())
}

fn unix_seconds_str() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn minimax_tts_get_config(app: AppHandle) -> Result<MinimaxTtsConfig, String> {
    let store = crate::config::settings_store(&app).map_err(|e| e.to_string())?;
    let cfg = TtsConfig::from_store(Some(&store));
    Ok(MinimaxTtsConfig {
        api_key_configured: cfg
            .minimax_tts_api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty()),
        reuse_llm: cfg.minimax_tts_reuse_llm,
        api_url: cfg.minimax_tts_api_url,
        model: cfg.minimax_tts_model,
    })
}

/// 账号可用的全部音色：云端列表（系统 / 克隆 / 生成）合并本地复刻记录。
#[tauri::command]
pub async fn minimax_tts_list_voices(app: AppHandle) -> Result<Vec<MinimaxVoiceView>, String> {
    let (cfg, key) = config_with_key(&app).map_err(|e| e.to_string())?;
    let mut voices: Vec<MinimaxVoiceView> =
        minimax_tts::fetch_voices(&cfg.minimax_tts_api_url, &key)
            .await
            .map_err(|e| format!("获取 MiniMax 音色列表失败: {e}"))?
            .into_iter()
            .map(|voice| MinimaxVoiceView {
                voice_id: voice.voice_id,
                name: voice.voice_name.unwrap_or_default(),
                kind: voice.kind,
            })
            .collect();
    for record in read_records(&app) {
        match voices
            .iter_mut()
            .find(|voice| voice.voice_id == record.voice_id)
        {
            Some(existing) => {
                existing.kind = "voice_cloning".to_string();
                if existing.name.is_empty() {
                    existing.name = record.name;
                }
            },
            None => voices.push(MinimaxVoiceView {
                voice_id: record.voice_id,
                name: record.name,
                kind: "voice_cloning".to_string(),
            }),
        }
    }
    Ok(voices)
}

/// 上传语音样本并复刻音色。
#[tauri::command]
pub async fn minimax_tts_clone_voice(
    app: AppHandle,
    voice_id: String,
    name: String,
    file_path: String,
    text: String,
    channel: tauri::ipc::Channel<MinimaxTtsProgress>,
) -> Result<MinimaxVoiceRecord, String> {
    let voice_id = voice_id.trim().to_string();
    if !minimax_tts::is_valid_voice_id(&voice_id) {
        return Err(
            "音色 ID 需为 8–256 位，首字符为英文字母，仅含字母、数字、-、_，且末位不能是 - 或 _"
                .into(),
        );
    }
    let text = text.trim().to_string();
    if text.chars().count() > MAX_CLONE_TEXT_CHARS {
        return Err(format!("试听文本不能超过 {MAX_CLONE_TEXT_CHARS} 个字符"));
    }

    // Android 上 dialog 返回 content:// URI，需先经 SAF bridge 复制到本地 cache
    let source =
        crate::ai_service::tts::local::saf_bridge::prepare_file_import_source(&app, &file_path)
            .await
            .map_err(|e| format!("读取语音样本失败: {e}"))?;
    let path = source.path;

    let result = async {
        const MAX_SAMPLE_BYTES: u64 = 20 * 1024 * 1024;
        let meta = std::fs::metadata(&path).map_err(|e| format!("读取语音样本失败: {e}"))?;
        if meta.len() > MAX_SAMPLE_BYTES {
            return Err(format!(
                "语音样本超过 20MB 限制（当前 {:.1}MB）",
                meta.len() as f64 / (1024.0 * 1024.0)
            ));
        }
        let (cfg, key) = config_with_key(&app).map_err(|e| e.to_string())?;

        let _ = channel.send(MinimaxTtsProgress {
            phase: "uploading".to_string(),
        });
        let file_id =
            minimax_tts::upload_voice_file(&cfg.minimax_tts_api_url, &key, &path, "voice_clone")
                .await
                .map_err(|e| format!("上传语音样本失败: {e}"))?;
        let _ = channel.send(MinimaxTtsProgress {
            phase: "cloning".to_string(),
        });
        // 试听文本与模型同时给出才请求试听音频；留空则只复刻
        let (text, model) = if text.is_empty() {
            (None, None)
        } else {
            (Some(text.as_str()), Some(cfg.minimax_tts_model.as_str()))
        };
        minimax_tts::clone_voice(
            &cfg.minimax_tts_api_url,
            &key,
            file_id,
            &voice_id,
            text,
            model,
        )
        .await
        .map_err(|e| format!("音色复刻失败: {e}"))?;

        let record = MinimaxVoiceRecord {
            voice_id: voice_id.clone(),
            name: if name.trim().is_empty() {
                voice_id.clone()
            } else {
                name.trim().to_string()
            },
            created_at: Some(unix_seconds_str()),
        };
        let _guard = voices_lock().lock().await;
        let mut records = read_records(&app);
        records.retain(|item| item.voice_id != record.voice_id);
        records.push(record.clone());
        write_records(&app, records).map_err(|e| e.to_string())?;
        let _ = channel.send(MinimaxTtsProgress {
            phase: "done".to_string(),
        });
        Ok(record)
    }
    .await;

    // SAF staged 文件无论成功失败都要清理
    if source.cleanup_after_import {
        let _ = tokio::fs::remove_file(&path).await;
    }
    result
}

/// 删除克隆 / 生成的音色（云端与本地记录一并移除）。
#[tauri::command]
pub async fn minimax_tts_delete_voice(
    app: AppHandle,
    voice_id: String,
    voice_type: String,
) -> Result<(), String> {
    if !matches!(voice_type.as_str(), "voice_cloning" | "voice_generation") {
        return Err("系统音色不可删除".into());
    }
    let (cfg, key) = config_with_key(&app).map_err(|e| e.to_string())?;
    minimax_tts::delete_voice(&cfg.minimax_tts_api_url, &key, &voice_type, &voice_id)
        .await
        .map_err(|e| format!("删除音色失败: {e}"))?;
    let _guard = voices_lock().lock().await;
    let mut records = read_records(&app);
    records.retain(|record| record.voice_id != voice_id);
    write_records(&app, records).map_err(|e| e.to_string())
}

/// 用指定音色试听；首次试听同时会激活尚未启用过的复刻音色。
#[tauri::command]
pub async fn minimax_tts_synthesize_preview(
    app: AppHandle,
    voice_id: String,
    text: String,
) -> Result<Vec<u8>, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_PREVIEW_TEXT_CHARS {
        return Err(format!("试听文本应为 1–{MAX_PREVIEW_TEXT_CHARS} 个字符"));
    }
    let (cfg, key) = config_with_key(&app).map_err(|e| e.to_string())?;
    let adapter = MinimaxTtsAdapter::new(
        cfg.minimax_tts_api_url,
        key,
        cfg.minimax_tts_model,
        voice_id,
        cfg.minimax_tts_speed,
        cfg.minimax_tts_vol,
        cfg.minimax_tts_pitch,
        cfg.minimax_tts_emotion,
        cfg.audio_format,
        String::new(),
    )
    .map_err(|e| e.to_string())?;
    adapter
        .generate_voice(text, "")
        .await
        .map_err(|e| format!("试听失败: {e}"))
}
