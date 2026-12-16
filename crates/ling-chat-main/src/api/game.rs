use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sea_orm::*;
use serde::Serialize;
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;
use tokio_util::sync::CancellationToken;

use crate::AppState;
use crate::ai_service::game_system::player_identity::bootstrap::apply_bound_identity_for_role;
use crate::ai_service::game_system::player_identity::{effective_user_alias, runtime_relations};
use crate::ai_service::game_system::scene_store::SceneStore;
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::ai_service::message_system::events;
use crate::ai_service::message_system::generator::{
    GeneratorDeps, GeneratorSource, MessageGenerator,
};
use crate::ai_service::message_system::responses;
use crate::ai_service::types::{
    AffectionVector, CharacterSettings, GameLine, LineAttributeExt, LineBase, Live2dSettings,
    NegativeVector,
};
use crate::config::{self, AppConfig};
use crate::db::entities::line;
use crate::db::entities::line::LineAttribute;
use crate::utils::prompt::{PromptOptions, PromptRole, sys_prompt_builder_by_settings_with_player};

// ========== 响应类型 ==========

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct PlayerIdentityInit {
    pub name: String,
    pub subtitle: String,
    pub prompt: String,
}

/// 对应前端 `WebInitData`（`src/api/services/game-info.ts`）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct WebInitData {
    pub character_settings: CharacterSettingsInit,
    pub current_interact_role_id: Option<i32>,
    pub onstage_roles_ids: Vec<i32>,
    pub background: String,
    pub background_effect: String,
    /// 天气层特效；与氛围层分开恢复，避免一层覆盖另一层
    pub weather_effect: String,
    pub background_music: String,
    pub current_scene_id: Option<String>,
    pub current_scene: Option<super::scene::SceneInfo>,
    /// 在场角色的设定（含主角与非主角），前端据此初始化 gameRoles 与 presentRoleIds
    pub onstage_roles: Vec<CharacterSettingsInit>,
    /// 初始化台词列表（至少包含一条 system 人设台词）
    pub lines: Vec<GameLineInit>,
    /// 场景感知开关（切换场景时是否自动产生旁白）
    pub scene_awareness_enabled: bool,
    /// 上次背景音乐曲目（从 session store 恢复）
    pub last_bgm_track: Option<String>,
    /// 上次背景音乐是否暂停
    pub last_bgm_paused: Option<bool>,
    /// 上次背景音乐播放模式
    pub last_bgm_mode: Option<String>,
    /// 上次环境音轨道（JSON 字符串，前端解析）
    pub last_ambient_tracks: Option<String>,
    pub player_role_id: Option<i32>,
    pub player_identity: PlayerIdentityInit,
    /// 本局绑定的存档 id（`None` = 还没开存档），前端据此锁定身份切换 UI。
    pub active_save_id: Option<i32>,
    /// 当前活跃剧本名（读档/进入剧本模式时非空），供前端还原剧本模式 UI
    pub active_script: Option<String>,
}

/// 精简的角色设定，匹配前端 `CharacterSettings` 接口
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct CharacterSettingsInit {
    pub ai_name: String,
    pub ai_subtitle: String,
    pub user_name: String,
    pub user_subtitle: String,
    pub character_id: Option<i32>,
    pub thinking_message: String,
    pub scale: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub scale_p: f64,
    pub offset_x_p: f64,
    pub offset_y_p: f64,
    pub bubble_top: i32,
    pub bubble_left: i32,
    pub clothes: Option<Vec<HashMap<String, String>>>,
    pub clothes_name: String,
    pub avatar_mode: Option<String>,
    pub body_part: Option<HashMap<String, serde_json::Value>>,
    pub live2d: Option<Live2dSettings>,
    pub avatar_mode_p: Option<String>,
    /// 桌宠无框模式，语义见 `CharacterSettings::pet_frameless`。
    pub pet_frameless: Option<bool>,
    pub character_folder: String,
    /// 该角色对玩家的六维好感度（存档全局变量里的当前值）。
    pub affection: Option<AffectionVector>,
    /// 该角色当前的六维负面情绪强度（同源存档全局变量）。
    pub negative: Option<NegativeVector>,
}

impl From<&CharacterSettings> for CharacterSettingsInit {
    fn from(s: &CharacterSettings) -> Self {
        Self {
            ai_name: s.ai_name.clone(),
            ai_subtitle: s.ai_subtitle.clone().unwrap_or_default(),
            user_name: s.user_name.clone(),
            user_subtitle: s.user_subtitle.clone().unwrap_or_default(),
            character_id: s.character_id,
            thinking_message: s.thinking_message.clone(),
            scale: s.scale,
            offset_x: s.offset_x,
            offset_y: s.offset_y,
            scale_p: s.scale_p,
            offset_x_p: s.offset_x_p,
            offset_y_p: s.offset_y_p,
            bubble_top: s.bubble_top,
            bubble_left: s.bubble_left,
            clothes: s.clothes.clone(),
            clothes_name: s.clothes_name.clone().unwrap_or_default(),
            avatar_mode: s.avatar_mode.clone(),
            body_part: s.body_part.clone(),
            live2d: s.live2d.clone(),
            avatar_mode_p: s.avatar_mode_p.clone(),
            pet_frameless: s.pet_frameless,
            character_folder: s.character_folder.clone(),
            affection: None,
            negative: None,
        }
    }
}

/// 前端用台词条目（匹配 `src/api/services/history.ts` 的 GameLine 接口）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct GameLineInit {
    pub content: String,
    pub attribute: String,
    pub sender_role_id: Option<i32>,
    pub display_name: Option<String>,
    pub original_emotion: Option<String>,
    pub predicted_emotion: Option<String>,
    pub action_content: Option<String>,
    pub audio_file: Option<String>,
    pub perceived_role_ids: Vec<i32>,
    /// 玩家消息序号（1-indexed），仅对 sender_role_id == Some(0) 的 User 行有值
    pub user_message_seq: Option<u32>,
    /// 该轮生成的思考链（仅每轮最后一条 assistant 行有值）。
    pub thinking: Option<String>,
    /// 该台词的第二语言（日语）译文，供日文界面显示；无译文时为 None。
    pub tts_content: Option<String>,
}

// ========== Tauri 命令 ==========

#[tauri::command]
pub async fn reactivate_tts(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let service = state.ai_service.lock().await;
    service
        .game_status
        .lock()
        .await
        .reactivate_all_voice_makers();
    tracing::info!("TTS 服务已通过 reactivate_tts 命令重新启用");
    Ok(())
}

/// 获取所有被台词引用的语音文件名。
async fn get_referenced_voice_files(db: &DatabaseConnection) -> Result<HashSet<String>, String> {
    line::Entity::find()
        .select_only()
        .column(line::Column::AudioFile)
        .filter(line::Column::AudioFile.is_not_null())
        .into_tuple::<Option<String>>()
        .all(db)
        .await
        .map(|v| v.into_iter().flatten().collect())
        .map_err(|e| format!("查询语音文件引用失败: {e}"))
}

/// 统计 voice/ 目录中的孤立文件。
fn count_orphan_files_in_voice_dir(
    voice_dir: &std::path::Path,
    referenced: &HashSet<String>,
) -> (usize, u64) {
    let mut files = 0usize;
    let mut size = 0u64;
    if !voice_dir.exists() {
        return (files, size);
    }
    if let Ok(entries) = std::fs::read_dir(voice_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if referenced.contains(&name) {
                continue;
            }
            files += 1;
            if let Ok(meta) = entry.metadata() {
                size += meta.len();
            }
        }
    }
    (files, size)
}

#[tauri::command]
pub async fn clear_tts_cache(app: AppHandle) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    let data_dir = crate::api::data_dir();
    let voice_dir = data_dir.join("voice");

    if !voice_dir.exists() {
        events::emit_tts_cleanup(&app, 0, 0, 0);
        return Ok(serde_json::json!({
            "success": true,
            "message": "TTS 缓存目录不存在，无需清理",
            "deleted": 0
        }));
    }

    let referenced = get_referenced_voice_files(&db).await?;
    let (orphan_files_before, orphan_size_before) =
        count_orphan_files_in_voice_dir(&voice_dir, &referenced);

    let mut deleted: u64 = 0;
    let mut failed: usize = 0;

    if let Ok(entries) = std::fs::read_dir(&voice_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            // 只删除未被数据库引用的孤立文件，避免破坏存档语音
            if referenced.contains(&name) {
                continue;
            }
            match std::fs::remove_file(&path) {
                Ok(()) => deleted += 1,
                Err(e) => {
                    tracing::warn!("删除 TTS 缓存文件失败 {:?}: {}", path, e);
                    failed += 1;
                },
            }
        }
    }

    let (orphan_files_after, orphan_size_after) =
        count_orphan_files_in_voice_dir(&voice_dir, &referenced);
    events::emit_tts_cleanup(&app, deleted, orphan_files_after, orphan_size_after);

    tracing::info!(
        "TTS 缓存清理完成: 删除 {} 个孤立文件, 失败 {} 个",
        deleted,
        failed
    );
    Ok(serde_json::json!({
        "success": failed == 0,
        "message": format!("已清理 {} 个孤立 TTS 缓存文件", deleted),
        "deleted": deleted,
        "failed": failed,
        "orphan_files_before": orphan_files_before,
        "orphan_size_before": orphan_size_before,
    }))
}

/// 老旧语音缓存阈值：14 天前的文件视为可清理。
const OLD_VOICE_CACHE_AGE: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// 从文件名里的 UUID v7 解析创建时间；非 v7（旧版 v4 uuid 或非 uuid 命名）返回 None。
fn voice_time_from_name(name: &str) -> Option<SystemTime> {
    let stem = name.split("_part_").next()?;
    let uuid = uuid::Uuid::parse_str(stem).ok()?;
    if uuid.get_version_num() != 7 {
        return None;
    }
    let (secs, nanos) = uuid.get_timestamp()?.to_unix();
    Some(UNIX_EPOCH + Duration::new(secs, nanos))
}

/// 取语音文件的创建时间：优先看文件名中的 UUID v7 时间戳，否则看文件修改时间。
fn voice_file_time(path: &std::path::Path, name: &str) -> Option<SystemTime> {
    voice_time_from_name(name).or_else(|| std::fs::metadata(path).ok()?.modified().ok())
}

/// 清理老旧语音缓存：删除 14 天前的语音文件，不区分是否被台词引用。
#[tauri::command]
pub async fn clean_old_tts_cache() -> Result<serde_json::Value, String> {
    let voice_dir = crate::api::data_dir().join("voice");
    if !voice_dir.exists() {
        return Ok(serde_json::json!({
            "success": true,
            "message": "TTS 缓存目录不存在，无需清理",
            "deleted": 0,
            "failed": 0,
        }));
    }

    let now = SystemTime::now();
    let mut deleted: u64 = 0;
    let mut failed: u64 = 0;

    if let Ok(entries) = std::fs::read_dir(&voice_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(created) = voice_file_time(&path, &name) else {
                continue;
            };
            // 时间在未来（时钟回拨等）时视为新文件，跳过
            let Ok(age) = now.duration_since(created) else {
                continue;
            };
            if age <= OLD_VOICE_CACHE_AGE {
                continue;
            }
            match std::fs::remove_file(&path) {
                Ok(()) => deleted += 1,
                Err(e) => {
                    tracing::warn!("删除老旧 TTS 缓存文件失败 {:?}: {}", path, e);
                    failed += 1;
                },
            }
        }
    }

    tracing::info!("老旧 TTS 缓存清理完成: 删除 {deleted} 个, 失败 {failed} 个");
    Ok(serde_json::json!({
        "success": failed == 0,
        "message": format!("已清理 {deleted} 个 14 天前的语音缓存文件"),
        "deleted": deleted,
        "failed": failed,
    }))
}

/// 判断字节是否值得压缩：已是 Opus 或 mp3 的跳过，其余音频一律压。
fn is_compressible(bytes: &[u8]) -> bool {
    if crate::utils::audio_transcode::is_opus(bytes) {
        return false;
    }
    match infer::get(bytes) {
        Some(kind) if kind.matcher_type() == infer::MatcherType::Audio => {
            !matches!(kind.extension(), "mp3")
        },
        _ => true,
    }
}

/// 压缩旧版语音缓存：把 wav/flac 等非 Opus 音频转为 Ogg Opus 落盘，并同步数据库引用。
#[tauri::command]
pub async fn compress_tts_cache(app: AppHandle) -> Result<serde_json::Value, String> {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("正在压缩旧版语音缓存中，请稍候".to_string());
    }

    let state = app.state::<AppState>();
    let db = state.db.clone();

    let voice_dir = crate::api::data_dir().join("voice");
    if !voice_dir.exists() {
        RUNNING.store(false, Ordering::SeqCst);
        return Ok(serde_json::json!({
            "success": true,
            "message": "TTS 缓存目录不存在，无需压缩",
            "total": 0,
        }));
    }

    // 同步扫描待压缩文件，得出总数供前端展示进度
    let mut targets: Vec<(std::path::PathBuf, String, u64)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&voice_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if !is_compressible(&bytes) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            targets.push((path, name, size));
        }
    }
    let total = targets.len() as u64;
    tracing::info!("开始压缩旧版语音缓存: 待压缩 {total} 个文件");

    let referenced = match get_referenced_voice_files(&db).await {
        Ok(r) => r,
        Err(e) => {
            RUNNING.store(false, Ordering::SeqCst);
            return Err(e);
        },
    };

    // 实际压缩放到后台任务，避免阻塞命令调用
    tokio::spawn(async move {
        let mut done = 0u64;
        let mut converted = 0u64;
        let mut failed = 0u64;
        let mut saved_bytes = 0u64;
        let started = Instant::now();
        events::emit_tts_compress(
            &app,
            &responses::TtsCompressResponse::new("progress", 0, total, 0, 0, 0),
        );

        for (path, name, old_size) in targets {
            let result = tokio::task::spawn_blocking({
                let path = path.clone();
                move || -> anyhow::Result<Vec<u8>> {
                    let bytes = std::fs::read(&path)?;
                    crate::utils::audio_transcode::to_opus(&bytes)
                }
            })
            .await;

            done += 1;
            match result {
                Ok(Ok(opus)) => {
                    let new_path = path.with_extension("opus");
                    if std::fs::write(&new_path, &opus).is_err() {
                        failed += 1;
                    } else {
                        let new_name = new_path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        saved_bytes =
                            saved_bytes.saturating_add(old_size.saturating_sub(opus.len() as u64));
                        // 旧文件被台词引用时，先更新数据库引用再删除，保证存档语音不悬空
                        let db_ok = if referenced.contains(&name) {
                            line::Entity::update_many()
                                .col_expr(
                                    line::Column::AudioFile,
                                    sea_orm::sea_query::Expr::val(new_name),
                                )
                                .filter(line::Column::AudioFile.eq(&name))
                                .exec(&db)
                                .await
                                .map(|_| true)
                                .unwrap_or(false)
                        } else {
                            true
                        };
                        if db_ok && std::fs::remove_file(&path).is_ok() {
                            converted += 1;
                        } else {
                            failed += 1;
                        }
                    }
                },
                _ => failed += 1,
            }

            // 进度事件节流：每完成 8 个或每 400ms 发一次，先到者触发
            if done % 8 == 0 || started.elapsed() >= Duration::from_millis(400) {
                events::emit_tts_compress(
                    &app,
                    &responses::TtsCompressResponse::new(
                        "progress",
                        done,
                        total,
                        converted,
                        failed,
                        saved_bytes,
                    ),
                );
            }
        }

        events::emit_tts_compress(
            &app,
            &responses::TtsCompressResponse::new(
                "done",
                done,
                total,
                converted,
                failed,
                saved_bytes,
            ),
        );
        RUNNING.store(false, Ordering::SeqCst);
        tracing::info!(
            "语音缓存压缩完成: 共 {} 个, 转换 {} 个, 失败 {} 个, 节省 {} 字节",
            total,
            converted,
            failed,
            saved_bytes
        );
    });

    Ok(serde_json::json!({
        "success": true,
        "message": format!("开始压缩旧版语音缓存，共 {} 个文件", total),
        "total": total,
    }))
}

/// 实时切换指定角色的语音语言，无需保存 settings.yml。
#[tauri::command]
pub async fn update_voice_lang(
    app: AppHandle,
    role_id: i32,
    lang: String,
) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let service = state.ai_service.lock().await;
    let mut gs = service.game_status.lock().await;

    gs.role_manager.update_role_voice_lang(role_id, &lang);

    tracing::info!("角色 {} 语音语言已实时切换为: {}", role_id, lang);
    Ok(serde_json::json!({
        "success": true,
        "role_id": role_id,
        "lang": lang,
    }))
}

#[tauri::command]
pub async fn get_tts_cache_info(app: AppHandle) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let db = state.db.clone();

    let data_dir = crate::api::data_dir();
    let voice_dir = data_dir.join("voice");

    let referenced = get_referenced_voice_files(&db).await?;

    let mut total_size: u64 = 0;
    let mut file_count: usize = 0;
    let mut orphan_size: u64 = 0;
    let mut orphan_files: usize = 0;

    if voice_dir.exists()
        && let Ok(entries) = std::fs::read_dir(&voice_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let size = if let Ok(metadata) = std::fs::metadata(&path) {
                metadata.len()
            } else {
                0
            };
            file_count += 1;
            total_size += size;
            if !referenced.contains(&name) {
                orphan_files += 1;
                orphan_size += size;
            }
        }
    }

    Ok(serde_json::json!({
        "size": total_size,
        "files": file_count,
        "orphan_size": orphan_size,
        "orphan_files": orphan_files,
    }))
}

#[tauri::command]
pub async fn init_game(app: AppHandle) -> Result<WebInitData, String> {
    let state = app.state::<AppState>();
    let service = state.ai_service.lock().await;
    build_web_init_data(&service, &app).await
}

// ========== 角色切换 ==========

#[tauri::command]
pub async fn select_character(app: AppHandle, character_id: i32) -> Result<WebInitData, String> {
    // 1. 从 DB 加载角色设定
    let state = app.state::<AppState>();

    crate::db::managers::role_repo::RoleRepo::get_role_by_id(&state.db, character_id)
        .await
        .map_err(|e| e.to_string())?
        .filter(|role| role.role_type == crate::db::entities::role::RoleType::Main)
        .ok_or("找不到可用的角色")?;

    // 1b. 换角色是会话边界：旧剧本必须真正停掉。否则它会一直阻塞在输入通道上，
    super::script::abort_running_script(&app).await;

    // 1c. 角色卡绑定了专属玩家身份时自动启用（只改当前身份指针，不生成旁白）。
    if let Err(e) =
        apply_bound_identity_for_role(&state.db, &crate::api::data_dir(), character_id).await
    {
        tracing::warn!("切换角色时应用绑定身份失败: {e}");
    }

    // 2. 读取 AppConfig 构建 PromptOptions
    let app_config = AppConfig::load(&app).unwrap_or_default();
    let prompt_options = PromptOptions::from_config(&app_config);

    // 3. 更新 AIService 状态
    {
        let mut service = state.ai_service.lock().await;
        service
            .init_game_status(Some(character_id), prompt_options)
            .await
            .map_err(|e| format!("初始化游戏状态失败: {}", e))?;
        service
            .seed_initial_affection(character_id)
            .await
            .map_err(|e| format!("初始化初始好感度失败: {}", e))?;
    }

    // 3b. 换角色等于开新一局：起算自动存档冷却（此刻不持 ai_service 锁）
    state.auto_save_manager.lock().await.arm_grace();

    // 4. 持久化上次游玩的角色 ID
    if let Ok(store) = app.store(config::STORE_FILE) {
        store.set(
            config::session::LAST_CHARACTER_ID.to_string(),
            JsonValue::Number((character_id as i64).into()),
        );
        let _ = store.save();
    }

    tracing::info!("切换角色成功: id={}", character_id,);

    let init = {
        let service = state.ai_service.lock().await;
        build_web_init_data(&service, &app).await?
    };
    crate::achievements::unlock_by_id(&app, "first_character_switch").await;
    Ok(init)
}

// ========== 清除对话 ==========

#[tauri::command]
pub async fn clear_conversation(app: AppHandle) -> Result<WebInitData, String> {
    let state = app.state::<AppState>();

    // 清空对话同样是会话边界，先真正停掉在跑的剧本（与切换角色同款收尾）
    super::script::abort_running_script(&app).await;

    // 串行化：等待正在进行的消息生成完成再重置
    let gen_lock = state.generation_lock.clone();
    let _lock = gen_lock.lock().await;

    {
        let mut service = state.ai_service.lock().await;
        service
            .reset_game_status()
            .await
            .map_err(|e| format!("重置对话失败: {}", e))?;
    }

    // 清空对话等于开新一局：起算自动存档冷却（此刻不持 ai_service 锁）
    state.auto_save_manager.lock().await.arm_grace();

    let init = {
        let service = state.ai_service.lock().await;
        build_web_init_data(&service, &app).await?
    };
    Ok(init)
}

/// 为台词列表计算玩家消息序号（1-indexed）。
pub fn compute_user_message_seqs(line_list: &[GameLine]) -> Vec<Option<u32>> {
    let mut count = 0u32;
    line_list
        .iter()
        .map(|gl| {
            if matches!(gl.attribute(), LineAttribute::User) {
                count += 1;
                Some(count)
            } else {
                None
            }
        })
        .collect()
}

/// 从 AIService 快照构建 WebInitData（不持锁的函数）
pub(crate) async fn build_web_init_data(
    service: &crate::ai_service::service::AIService,
    app: &AppHandle,
) -> Result<WebInitData, String> {
    let character_settings = {
        let cid = service.init_character_id.unwrap_or(0);
        let settings = service
            .get_role_settings_by_id(cid)
            .await
            .map_err(|e| format!("获取角色设定失败: {}", e))?;
        let mut init = CharacterSettingsInit::from(&settings);
        // get_role_settings_by_id 经由 role_manager.get_role 加载角色，好感度随之就绪
        let loaded = service.game_status.lock().await;
        if let Some(role) = loaded.role_manager.get_loaded(cid) {
            init.affection = Some(role.affection);
            init.negative = Some(role.negative);
        }
        init
    };

    let (
        lines,
        current_scene_id,
        current_scene,
        current_role_id,
        onstage_roles_ids,
        onstage_roles,
        background,
        background_effect,
        weather_effect,
        background_music,
        scene_awareness_enabled,
        player_role_id,
        player_identity,
        active_save_id,
        active_script,
    ) = {
        let mut gs = service.game_status.lock().await;
        let seqs = compute_user_message_seqs(&gs.line_list);
        let lines: Vec<GameLineInit> = gs
            .line_list
            .iter()
            .zip(seqs.iter())
            .map(|(gl, &seq)| GameLineInit {
                content: gl.base.content.clone(),
                attribute: gl.base.attribute.as_str().to_string(),
                sender_role_id: gl.base.sender_role_id,
                display_name: gl.base.display_name.clone(),
                original_emotion: gl.base.original_emotion.clone(),
                predicted_emotion: gl.base.predicted_emotion.clone(),
                action_content: gl.base.action_content.clone(),
                audio_file: gl.base.audio_file.clone(),
                perceived_role_ids: gl.perceived_role_ids.clone(),
                user_message_seq: seq,
                thinking: gl.base.thinking.clone(),
                tts_content: gl.base.tts_content.clone(),
            })
            .collect();

        let mut sid = gs.current_scene_id.clone();

        // 若无当前场景，尝试从 store 恢复上次选择的场景
        if sid.is_none()
            && let Ok(store) = app.store(config::STORE_FILE)
            && let Some(v) = store.get(config::session::LAST_SCENE_ID)
            && let Some(id) = v.as_str()
        {
            sid = Some(id.to_string());
        }

        // 若仍无场景，随机选一个
        if sid.is_none() {
            let store = SceneStore::new(&service.data_dir);
            if let Ok(scenes) = store.load_all()
                && !scenes.is_empty()
            {
                let idx = chrono::Utc::now().timestamp_subsec_nanos() as usize % scenes.len();
                sid = Some(scenes[idx].id.clone());
            }
        }

        // 上面补出来的场景只算「补齐当前场景」，不是用户切了景——因此不动剧本临时背景
        if sid != gs.current_scene_id {
            gs.current_scene_id = sid.clone();
        }

        let current_scene = sid
            .as_deref()
            .and_then(|id| {
                SceneStore::new(&service.data_dir)
                    .find_by_id(id)
                    .ok()
                    .flatten()
            })
            .map(|scene| super::scene::model_to_info(&scene));
        gs.sync_background_with_scene(
            current_scene
                .as_ref()
                .and_then(|scene| scene.background.clone()),
        );

        // 从 store 恢复场景感知开关
        if let Ok(store) = app.store(config::STORE_FILE)
            && let Some(v) = store.get(config::session::SCENE_AWARENESS_ENABLED)
        {
            gs.scene_awareness_enabled = v.as_bool().unwrap_or(true);
        }
        let scene_awareness = gs.scene_awareness_enabled;

        // 收集在场角色的设定信息，供前端初始化 gameRoles / presentRoleIds
        let onstage_roles: Vec<CharacterSettingsInit> = gs
            .onstage_role_ids
            .iter()
            .filter_map(|&id| {
                gs.role_manager.get_loaded(id).map(|r| {
                    let mut settings = CharacterSettingsInit::from(&r.settings);
                    // 这其中 clothes 需要额外处理。
                    settings.clothes_name = r.current_clothes.clone();
                    settings.affection = Some(r.affection);
                    settings.negative = Some(r.negative);
                    settings
                })
            })
            .collect();

        let player_role_id = gs.player.player_role_id;
        let player_identity = PlayerIdentityInit {
            name: gs.player.user_name.clone(),
            subtitle: gs.player.user_subtitle.clone(),
            prompt: gs.player.user_prompt.clone(),
        };
        // 剧本模式名（启动时 script_status 恒为 None，不影响 init_game 路径）
        let active_script = gs.script_status.as_ref().map(|s| s.name.clone());

        (
            lines,
            sid,
            current_scene,
            gs.current_role_id,
            gs.onstage_role_ids.clone(),
            onstage_roles,
            gs.background.clone(),
            gs.background_effect.clone(),
            gs.weather_effect.clone(),
            gs.background_music.clone(),
            scene_awareness,
            player_role_id,
            player_identity,
            gs.active_save_id,
            active_script,
        )
    };

    // 从 session store 恢复上次会话状态（服装、音乐、环境音）
    let (last_bgm_track, last_bgm_paused, last_bgm_mode, last_ambient_tracks) = {
        let store = app.store(config::STORE_FILE).ok();
        let read_str = |key: &str| -> Option<String> {
            store
                .as_ref()
                .and_then(|s| s.get(key))
                .and_then(|v| v.as_str().map(String::from))
        };
        let read_bool = |key: &str| -> Option<bool> {
            store
                .as_ref()
                .and_then(|s| s.get(key))
                .and_then(|v| v.as_bool())
        };
        (
            read_str(config::session::LAST_BGM_TRACK),
            read_bool(config::session::LAST_BGM_PAUSED),
            read_str(config::session::LAST_BGM_MODE),
            read_str(config::session::LAST_AMBIENT_TRACKS),
        )
    };

    let result = WebInitData {
        character_settings,
        current_interact_role_id: current_role_id,
        onstage_roles_ids,
        onstage_roles,
        background,
        background_effect,
        weather_effect,
        background_music,
        current_scene_id,
        current_scene,
        lines,
        scene_awareness_enabled,
        last_bgm_track,
        last_bgm_paused,
        last_bgm_mode,
        last_ambient_tracks,
        player_role_id,
        player_identity,
        active_save_id,
        active_script,
    };
    Ok(result)
}

// ============================================================
// 多人对话：将角色加入场景
// ============================================================

#[tauri::command]
pub async fn add_role_to_scene(app: AppHandle, role_id: i32) -> Result<JsonValue, String> {
    if role_id == 0 {
        return Err("无法添加玩家角色 (role_id=0)".to_string());
    }

    let state = app.state::<AppState>();
    let db = &state.db;

    // 提前加载配置（PromptOptions 在 Phase 1 和 Phase 2 之间共享）
    let app_config = AppConfig::load(&app).unwrap_or_default();
    let prompt_options = PromptOptions::from_config(&app_config);

    // Phase 1: 加载角色 → 注入 System prompt（在 onstage_role 之前） → 上台 → 刷新记忆
    let role_name = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        // 剧本模式下不允许手动添加
        if gs.script_status.is_some() {
            return Err("剧本模式下无法手动添加角色到场景".to_string());
        }

        // 已在场
        if gs.present_role_ids.contains(&role_id) {
            return Ok(serde_json::json!({"success": false, "message": "角色已在场景中"}));
        }

        // 确保角色已加载到 role_manager
        gs.get_role(db, role_id)
            .await
            .map_err(|e| format!("加载角色失败: {}", e))?;

        let (name, system_prompt) = {
            let role = gs
                .role_manager
                .get_loaded(role_id)
                .ok_or_else(|| "角色未加载".to_string())?;
            let name = role
                .display_name
                .clone()
                .unwrap_or_else(|| format!("角色{}", role_id));

            let speaker_relations = runtime_relations::load_effective(role_id, &gs);
            let alias = effective_user_alias(&role.settings, &gs.player.user_name);
            let player_block =
                crate::ai_service::game_system::player_identity::persona::player_block_for(
                    &gs,
                    role_id,
                    &role.settings,
                    &alias,
                    &speaker_relations,
                );

            let system_prompt = sys_prompt_builder_by_settings_with_player(
                &role.settings,
                &alias,
                &player_block,
                prompt_options,
            );
            (name, system_prompt)
        };

        // 注入 System 行必须在 onstage_role 之前；已有本角色 System 行时不重复添加。
        let already_has_system = gs.line_list.iter().any(|l| {
            matches!(l.attribute(), LineAttribute::System) && l.base.sender_role_id == Some(role_id)
        });
        if !already_has_system {
            gs.add_line(
                db,
                LineBase {
                    content: system_prompt,
                    attribute: LineAttributeExt(LineAttribute::System),
                    sender_role_id: Some(role_id),
                    display_name: Some(name.clone()),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| format!("添加角色 system prompt 失败: {}", e))?;
        } else {
            tracing::info!("角色 {} 已有 system prompt，跳过重复注入", role_id);
        }

        // 上台 + 刷新记忆（让新角色感知后续台词）
        gs.onstage_role(role_id);

        let player_role_id = gs.player.player_role_id;
        gs.seed_player_affection(db, role_id, player_role_id)
            .await
            .map_err(|e| format!("播种好感度失败: {}", e))?;

        // 阵容变了 → 在场角色人设行里的「你眼里的其他角色」全部过期，重建后刷新记忆。
        crate::ai_service::game_system::player_identity::persona::rebuild_and_refresh(
            &mut gs,
            db,
            prompt_options,
        )
        .await
        .map_err(|e| format!("重建在场角色人设行失败: {}", e))?;

        tracing::info!("角色 {} ({}) 加入场景", role_id, name);
        name
    }; // 释放 GameStatus 锁

    // Phase 2: 添加入场旁白
    {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        // 新角色此前不在场，场景与天气旁白都不在它的感知里，先单独写给它
        gs.add_scene_brief_for_role(db, role_id)
            .await
            .map_err(|e| format!("添加入场现场速写失败: {}", e))?;

        let line = PromptLine::new(PromptRole::Narrator, format!("{role_name}加入了对话"))
            .display_name("系统")
            .into_base();
        gs.add_line(db, line)
            .await
            .map_err(|e| format!("添加系统台词失败: {}", e))?;
    }

    crate::achievements::spawn_unlock(&app, "multi_character");
    Ok(serde_json::json!({"success": true, "message": format!("{} 已加入对话", role_name)}))
}

// ============================================================
// 多人对话：将角色移出场景
// ============================================================

#[tauri::command]
pub async fn remove_role_from_scene(app: AppHandle, role_id: i32) -> Result<JsonValue, String> {
    if role_id == 0 {
        return Err("无法移除玩家角色 (role_id=0)".to_string());
    }

    let state = app.state::<AppState>();
    let db = &state.db;
    // 阵容变化后要重建在场角色的人设行，配置在锁外读取
    let prompt_options = PromptOptions::from_config(&AppConfig::load(&app).unwrap_or_default());

    let (role_name, switched_to) = {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        // 剧本模式下不允许手动移除
        if gs.script_status.is_some() {
            return Err("剧本模式下无法手动让角色退场".to_string());
        }

        // 主角不可退场
        if gs.main_role_id == Some(role_id) {
            return Err("无法移除主角".to_string());
        }

        // 不在场
        if !gs.present_role_ids.contains(&role_id) {
            return Ok(serde_json::json!({"success": false, "message": "角色不在场景中"}));
        }

        let name = gs
            .role_manager
            .get_loaded(role_id)
            .and_then(|r| r.display_name.clone())
            .unwrap_or_else(|| format!("角色{}", role_id));

        // 从舞台和在场集合中移除
        gs.offstage_role(role_id);

        // 如果退场角色是当前说话者，切回主角（避免后续对话指向已退场角色）
        let mut switched_to: Option<(i32, String)> = None;
        if gs.current_role_id == Some(role_id) {
            gs.current_role_id = gs.main_role_id;
            // 收集主角信息，用于 lock 外 emit character:switch
            if let Some(main_id) = gs.main_role_id {
                let main_name = gs
                    .role_manager
                    .get_loaded(main_id)
                    .and_then(|r| r.display_name.clone())
                    .unwrap_or_else(|| format!("角色{}", main_id));
                switched_to = Some((main_id, main_name));
            }
        }

        // 阵容变了：在场角色人设行里的「你眼里的其他角色」全部过期，
        // 与加入场景、切换说话者保持同一处理（内部会刷新记忆）
        crate::ai_service::game_system::player_identity::persona::rebuild_and_refresh(
            &mut gs,
            db,
            prompt_options,
        )
        .await
        .map_err(|e| format!("重建在场角色人设行失败: {}", e))?;

        tracing::info!("角色 {} ({}) 退出场景", role_id, name);
        (name, switched_to)
    }; // 释放 GameStatus 锁

    // 若切换了 current_role_id，通知前端
    if let Some((target_id, target_name)) = switched_to {
        let payload = serde_json::json!({
            "type": "character_switch",
            "roleId": target_id,
            "characterName": target_name,
        });
        if let Err(e) = app.emit(
            crate::ai_service::game_system::world_actions::EVENT_CHARACTER_SWITCH,
            &payload,
        ) {
            tracing::warn!("emit character:switch 失败: {e}");
        }
    }

    // 添加退场旁白
    {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        let line = PromptLine::new(PromptRole::Narrator, format!("{role_name}离开了对话"))
            .display_name("系统")
            .into_base();
        gs.add_line(db, line)
            .await
            .map_err(|e| format!("添加系统台词失败: {}", e))?;
    }

    Ok(serde_json::json!({"success": true, "message": format!("{} 已离开对话", role_name)}))
}

// ============================================================
// 玩家入场问候
// ============================================================

#[tauri::command]
pub async fn notify_player_entry(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();

    // Phase 1: 去重 & 添加旁白台词
    let greeting_anchor_hint;
    {
        let svc = state.ai_service.lock().await;
        let mut gs = svc.game_status.lock().await;

        if gs.entry_greeting_done {
            return Ok(());
        }
        gs.entry_greeting_done = true;

        let current_role_id = match gs.current_role_id {
            Some(id) => id,
            None => {
                tracing::info!("[Entry] 没有当前角色，跳过问候");
                return Ok(());
            },
        };

        let ai_name = gs
            .role_manager
            .get_loaded(current_role_id)
            .and_then(|r| r.display_name.clone())
            .unwrap_or_else(|| format!("角色{}", current_role_id));

        let player_name = if gs.player.user_name.is_empty() {
            "玩家".to_string()
        } else {
            gs.player.user_name.clone()
        };

        let has_history = gs
            .line_list
            .iter()
            .any(crate::ai_service::game_system::auto_save::is_real_dialogue);
        let greeting = if has_history {
            format!("{}回来了", player_name)
        } else {
            format!("{}看到{}过来了", ai_name, player_name)
        };

        let time_info = chrono::Local::now()
            .format("（现在是%_m月%_d日，%H:%M）")
            .to_string()
            .replace(' ', "");
        let greeting_with_time = format!("{}，{}", greeting, time_info);

        gs.add_line(
            &state.db,
            PromptLine::new(PromptRole::Narrator, greeting_with_time.as_str()).into_base(),
        )
        .await
        .map_err(|e| format!("添加入场问候台词失败: {}", e))?;
        // 本轮 user 块就是刚写的问候行，之后的评估结果挂回它。
        greeting_anchor_hint = gs.line_list.len().checked_sub(1);

        tracing::info!("[Entry] 已添加问候台词: {}", greeting);
    } // 释放锁

    // 进入游戏等于开一局：起算自动存档冷却，让玩家有机会先读回上一局的自动存档，
    // 而不是刚进门就被这轮问候的自动存档盖掉（此刻不持 ai_service 锁）
    state.auto_save_manager.lock().await.arm_grace();

    // Phase 2: 触发 AI 响应（suppress_thinking=true，不显示思考指示器）
    let llm = crate::ai_service::llm::slot_snapshot(&state.chat.llm)
        .await
        .ok_or_else(|| "LLM 未配置".to_string())?;
    let concurrency = AppConfig::load(&app)
        .map(|c| c.consumers as usize)
        .unwrap_or(1)
        .max(1);
    let game_status = {
        let svc = state.ai_service.lock().await;
        svc.game_status.clone()
    };
    // 捕获当前试玩代号（自由对话恒等，行为不变）
    let preview_generation = game_status.lock().await.preview_generation;

    let deps = GeneratorDeps {
        source: GeneratorSource::EntryGreeting,
        app: app.clone(),
        db: state.db.clone(),
        game_status,
        processor: state.chat.processor.clone(),
        translator: state.chat.translator.clone(),
        llm,
        tool_registry: state.tool_registry.clone(),
        concurrency,
        god_agent: state.god_agent.clone(),
        suppress_thinking: true,
        generation: preview_generation,
        is_preview: false,
        transient_image: None,
        round_anchor_hint: greeting_anchor_hint,
        // 入场问候不设停止入口
        cancel_token: CancellationToken::new(),
    };

    let generator = MessageGenerator::new(deps);
    let gen_lock = state.generation_lock.clone();

    tokio::spawn(async move {
        let _lock = gen_lock.lock().await;
        match generator.process_message(None).await {
            Ok(acc) => tracing::info!("[Entry] 入场问候生成完成，长度: {}", acc.len()),
            Err(e) => tracing::error!("[Entry] 入场问候生成失败: {:#}", e),
        }
    });

    Ok(())
}
