/// 聊天附件：图片走识图投递，音频走音频投递，文本直接作为旁白。
pub(super) enum Attachment {
    Image {
        bytes: Vec<u8>,
    },
    Audio {
        name: String,
        bytes: Vec<u8>,
        format: String,
    },
    Text {
        name: String,
        content: String,
    },
}

const MAX_ATTACHMENTS: usize = 3;
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
pub(crate) const MAX_AUDIO_BYTES: u64 = 30 * 1024 * 1024;
const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 2000;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "amr"];
const TEXT_EXTS: &[&str] = &[
    "txt", "md", "json", "csv", "log", "yaml", "yml", "toml", "xml", "ini",
];
const VIDEO_EXTS: &[&str] = &["mp4", "mov", "webm", "mkv", "avi"];

pub(super) fn attachment_names(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.clone())
        })
        .collect()
}

/// 按扩展名读取并校验附件；任何一个不合规都整体拒绝，避免半途发出。
pub(super) fn load_attachments(paths: &[String]) -> Result<Vec<Attachment>, String> {
    if paths.len() > MAX_ATTACHMENTS {
        return Err(format!("每条消息最多附带 {MAX_ATTACHMENTS} 个文件"));
    }
    let mut out = Vec::with_capacity(paths.len());
    for (path, name) in paths.iter().zip(attachment_names(paths)) {
        let ext = std::path::Path::new(path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let ext = ext.as_str();
        if VIDEO_EXTS.contains(&ext) {
            return Err("暂不支持视频识别".to_string());
        }
        let (limit, label) = if IMAGE_EXTS.contains(&ext) {
            (MAX_IMAGE_BYTES, "图片")
        } else if AUDIO_EXTS.contains(&ext) {
            (MAX_AUDIO_BYTES, "音频")
        } else if TEXT_EXTS.contains(&ext) {
            (MAX_TEXT_BYTES, "文本")
        } else {
            return Err(format!("不支持的文件类型「{name}」"));
        };
        let size = std::fs::metadata(path)
            .map_err(|e| format!("无法读取文件「{name}」：{e}"))?
            .len();
        if size > limit {
            let limit_mb = limit / 1024 / 1024;
            return Err(format!("{label}「{name}」超过 {limit_mb} MB 上限"));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("无法读取文件「{name}」：{e}"))?;
        out.push(match label {
            "图片" => Attachment::Image { bytes },
            "音频" => Attachment::Audio {
                name,
                bytes,
                format: ext.to_string(),
            },
            _ => {
                let text = String::from_utf8_lossy(&bytes);
                let mut content: String = text.chars().take(MAX_TEXT_CHARS).collect();
                if text.chars().nth(MAX_TEXT_CHARS).is_some() {
                    content.push_str("……（后文已截断）");
                }
                Attachment::Text { name, content }
            },
        });
    }
    let images = out
        .iter()
        .filter(|a| matches!(a, Attachment::Image { .. }))
        .count();
    if images > 1 {
        return Err("每条消息最多附带 1 张图片".to_string());
    }
    Ok(out)
}

/// 保存高级语音输入的录音（前端以原始字节发来的 WAV），返回临时文件路径，随后作为音频附件发送。
/// 顺手清掉一天前的旧录音。
#[tauri::command]
pub async fn save_voice_recording(request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("录音数据格式错误".to_string());
    };
    if bytes.len() as u64 > MAX_AUDIO_BYTES {
        let limit_mb = MAX_AUDIO_BYTES / 1024 / 1024;
        return Err(format!("录音超过 {limit_mb} MB 上限"));
    }
    let dir = std::env::temp_dir().join("ling-chat-recordings");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建录音目录：{e}"))?;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let day = std::time::Duration::from_secs(24 * 3600);
        for entry in entries.flatten() {
            let expired = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > day));
            if expired {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let name = chrono::Local::now()
        .format("录音_%m%d_%H%M%S.wav")
        .to_string();
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| format!("保存录音失败：{e}"))?;
    Ok(path.to_string_lossy().into_owned())
}
