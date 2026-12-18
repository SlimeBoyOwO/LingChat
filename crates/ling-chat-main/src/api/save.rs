use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::ai_service::game_system::auto_save;
use crate::ai_service::game_system::game_status::{GameStatusSnapshot, PlayerReadAnchor};
use crate::ai_service::game_system::player_identity::IdentityStore;
use crate::api::game::WebInitData;
use crate::api::game::build_web_init_data;
use crate::config::AppConfig;
use crate::db::managers::role_repo::RoleRepo;
use crate::db::managers::save_repo::SaveRepo;
use crate::utils::prompt::PromptOptions;

// ========== 响应类型 ==========

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct SaveListItem {
    pub id: i32,
    pub title: String,
    pub create_date: String,
    pub update_date: String,
    pub last_message: Option<String>,
    pub screenshot: Option<String>,
    pub identity_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct SaveListResponse {
    pub saves: Vec<SaveListItem>,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct CreateSaveResponse {
    pub save_id: i32,
    pub message: String,
}

// ========== 辅助函数 ==========

fn format_datetime(dt: &chrono::NaiveDateTime) -> String {
    dt.and_utc().to_rfc3339()
}

async fn save_screenshot_file(save_id: i32, source_path: &str) -> Result<(), String> {
    let screenshots_dir = super::data_dir().join("screenshots");
    std::fs::create_dir_all(&screenshots_dir).map_err(|e| e.to_string())?;
    let dest_path = screenshots_dir.join(format!("{}.png", save_id));
    std::fs::copy(source_path, &dest_path)
        .map_err(|e| format!("复制截图文件失败: {} → {:?}: {}", source_path, dest_path, e))?;
    Ok(())
}

fn resolve_script_progress(
    script_status: &crate::ai_service::types::ScriptStatus,
    anchor: Option<&PlayerReadAnchor>,
) -> (String, String, i32, String) {
    match anchor {
        Some(anchor) => anchor.to_running_script_parts(script_status),
        None => (
            script_status.path_key().replace('\\', "/"),
            script_status.current_chapter_key.clone(),
            script_status.current_event_process,
            serde_json::to_string(&script_status.vars).unwrap_or_default(),
        ),
    }
}

/// 从手动存档命令的前端参数组装阅读锚点；四元组不齐时返回 None。
fn anchor_from_params(
    player_chapter: Option<String>,
    player_event_index: Option<i32>,
    player_line_count: Option<i32>,
    player_vars_json: Option<String>,
    player_current_line: Option<String>,
    player_background: Option<String>,
    player_present_role_ids: Option<Vec<i32>>,
) -> Option<PlayerReadAnchor> {
    let vars = serde_json::from_str(&player_vars_json?).ok()?;
    Some(PlayerReadAnchor {
        script_key: String::new(),
        chapter: player_chapter?,
        event_index: player_event_index?,
        line_count: player_line_count?,
        vars,
        current_line: player_current_line.filter(|s| !s.trim().is_empty()),
        background: player_background,
        present_role_ids: player_present_role_ids,
    })
}

// ========== Tauri 命令 ==========

#[tauri::command]
pub async fn list_saves(
    app: AppHandle,
    page: Option<u64>,
    page_size: Option<u64>,
) -> Result<SaveListResponse, String> {
    let state = app.state::<AppState>();
    let db = &state.db;
    let page = page.unwrap_or(1);
    let page_size = page_size.unwrap_or(50);

    let total = SaveRepo::count_saves(db)
        .await
        .map_err(|e| format!("查询存档总数失败: {}", e))?;

    let saves = SaveRepo::list_saves(db, page, page_size)
        .await
        .map_err(|e| format!("查询存档列表失败: {}", e))?;

    // 1. 获取所有 last_message_id 并批量查询内容
    let last_msg_ids: Vec<i32> = saves.iter().filter_map(|s| s.last_message_id).collect();
    let mut lines_map = std::collections::HashMap::new();
    if !last_msg_ids.is_empty() {
        use crate::db::entities::line;
        use sea_orm::entity::prelude::*;
        if let Ok(lines) = line::Entity::find()
            .filter(line::Column::Id.is_in(last_msg_ids))
            .all(db)
            .await
        {
            for l in lines {
                lines_map.insert(l.id, l.content);
            }
        }
    }

    let data_dir = super::data_dir();
    let screenshots_dir = data_dir.join("screenshots");

    // 身份名解析：一次查玩家角色表（替代逐档查询的 N+1）。
    use crate::db::entities::role::{self, RoleType};
    use sea_orm::entity::prelude::*;
    let player_role_names: std::collections::HashMap<i32, String> = role::Entity::find()
        .filter(role::Column::RoleType.eq(RoleType::Player))
        .all(db)
        .await
        .map_err(|e| format!("读取玩家角色失败: {}", e))?
        .into_iter()
        .map(|m| (m.id, m.name))
        .collect();

    let items: Vec<SaveListItem> = saves
        .into_iter()
        .map(|s| {
            let last_message = s.last_message_id.and_then(|id| lines_map.get(&id).cloned());
            let screenshot_path = screenshots_dir.join(format!("{}.png", s.id));
            let screenshot = if screenshot_path.exists() {
                Some(screenshot_path.to_string_lossy().to_string())
            } else {
                None
            };
            let identity_name = s
                .player_role_id
                .and_then(|role_id| player_role_names.get(&role_id).cloned());

            SaveListItem {
                id: s.id,
                title: s.title,
                create_date: format_datetime(&s.create_date),
                update_date: format_datetime(&s.update_date),
                last_message,
                screenshot,
                identity_name,
            }
        })
        .collect();

    Ok(SaveListResponse {
        saves: items,
        total,
    })
}

#[tauri::command]
pub async fn create_save(
    app: AppHandle,
    title: String,
    screenshot_path: Option<String>,
    player_chapter: Option<String>,
    player_event_index: Option<i32>,
    player_line_count: Option<i32>,
    player_vars_json: Option<String>,
    player_current_line: Option<String>,
    player_background: Option<String>,
    player_present_role_ids: Option<Vec<i32>>,
) -> Result<CreateSaveResponse, String> {
    let state = app.state::<AppState>();
    let db = &state.db;

    let mut service = state.ai_service.lock().await;
    let (mut lines, has_script, director_source, generation) = {
        let gs = service.game_status.lock().await;
        (
            gs.line_list.clone(),
            gs.script_status.is_some(),
            gs.active_save_id,
            gs.session_generation,
        )
    };
    let mut anchor = anchor_from_params(
        player_chapter,
        player_event_index,
        player_line_count,
        player_vars_json,
        player_current_line,
        player_background,
        player_present_role_ids,
    );
    let baseline_hash = auto_save::hash_of_real_lines(&lines);

    // 只落库玩家已读到的台词：引擎预生成的未读台词不进存档，
    // 否则存档列表预览会剧透，读档时还得再截一次。
    if has_script && let Some(anchor) = anchor.as_mut() {
        anchor.truncate_to_read_position(&mut lines);
    }

    // 1. 创建 save 行
    let save_model = SaveRepo::create_save(db, &title)
        .await
        .map_err(|e| format!("创建存档失败: {}", e))?;
    let save_id = save_model.id;

    {
        let player_role_id = service.game_status.lock().await.player.player_role_id;
        if player_role_id.is_some() {
            SaveRepo::update_save_player_role(db, save_id, player_role_id)
                .await
                .map_err(|e| format!("记录玩家角色失败: {}", e))?;
        }
    }

    // 复制截图到 screenshots 目录
    if let Some(ref path) = screenshot_path {
        let _ = save_screenshot_file(save_id, path).await;
    }

    // 2. 同步台词
    let synced_ids = if lines.is_empty() {
        Vec::new()
    } else {
        SaveRepo::sync_lines(db, save_id, &lines, false)
            .await
            .map_err(|e| format!("同步台词失败: {}", e))?
    };

    // 3. 设置主角
    if let Some(main_id) = service.game_status.lock().await.main_role_id {
        SaveRepo::update_save_main_role(db, save_id, Some(main_id))
            .await
            .map_err(|e| format!("设置主角失败: {}", e))?;
    }

    // 4. 写入 GameStatus 快照（画面按玩家位置覆盖，避免存下引擎预生成跑到的背景/在场人物）
    let mut snapshot = service.game_status.lock().await.to_snapshot();
    if let Some(anchor) = anchor.as_ref() {
        if let Some(bg) = anchor.background.as_ref() {
            snapshot.background = bg.clone();
        }
        if let Some(ids) = anchor.present_role_ids.as_ref() {
            snapshot.present_role_ids = ids.clone();
        }
    }
    let snapshot_json =
        serde_json::to_string(&snapshot).map_err(|e| format!("序列化状态失败: {}", e))?;
    SaveRepo::update_save_status(db, save_id, &snapshot_json)
        .await
        .map_err(|e| format!("保存状态失败: {}", e))?;

    {
        let mut gs = service.game_status.lock().await;
        if let Err(e) = gs.rebind_letters(db, save_id).await {
            tracing::warn!("存档信纸同步失败: {e}");
        }
        gs.active_save_id = Some(save_id);
        SaveRepo::bind_line_ids(&mut gs.line_list, &synced_ids);
    }

    // 6. 持久化 MemoryBank
    let wrote_notes = service
        .persist_memory_banks(save_id)
        .await
        .map_err(|e| format!("保存记忆库失败: {}", e))?;
    crate::achievements::spawn_unlock(&app, "save_written");
    if wrote_notes {
        crate::achievements::spawn_unlock(&app, "memory_triggered");
    }

    // 7. 持久化剧本状态（若有）
    let script_status_snapshot = service.game_status.lock().await.script_status.clone();
    match script_status_snapshot {
        Some(script_status) => {
            let (script_folder, chapter, event_index, vars_json) =
                resolve_script_progress(&script_status, anchor.as_ref());
            let _ = SaveRepo::upsert_running_script(
                db,
                save_id,
                &script_folder,
                &vars_json,
                &chapter,
                event_index,
            )
            .await
            .map_err(|e| eprintln!("[SAVE_WARN] create_save: 保存剧本状态失败: {}", e));
        },
        None => {
            // 当前无剧本在跑：清掉该存档早年关联的旧进度行，避免读档误续跑已结束的剧本
            if let Err(e) = SaveRepo::clear_running_script(db, save_id).await {
                eprintln!("[SAVE_WARN] create_save: 清理旧剧本状态失败: {}", e);
            }
        },
    }

    drop(service);
    persist_director(&state, director_source, generation, save_id).await;
    state
        .auto_save_manager
        .lock()
        .await
        .set_baseline(baseline_hash);

    Ok(CreateSaveResponse {
        save_id,
        message: "存档创建成功".into(),
    })
}

#[tauri::command]
pub async fn load_save(app: AppHandle, save_id: i32) -> Result<WebInitData, String> {
    let state = app.state::<AppState>();
    let db = &state.db;

    crate::api::script::abort_running_script(&app).await;

    let mut service = state.ai_service.lock().await;

    // 1. 获取存档
    let save_model = SaveRepo::get_save_by_id(db, save_id)
        .await
        .map_err(|e| format!("查询存档失败: {}", e))?
        .ok_or_else(|| format!("存档 {} 不存在", save_id))?;

    // 2. 读取剧本进度并构造恢复版 ScriptStatus（若有）
    let mut resume_line_count: Option<usize> = None;
    let resume_script: Option<crate::ai_service::types::ScriptStatus> =
        match save_model.running_script_id {
            Some(rs_id) => match SaveRepo::get_running_script(db, rs_id).await {
                Ok(Some(rs)) => {
                    // 统一分隔符：旧档可能存 Windows 反斜杠的 path_key，或旧版的 folder_key
                    let saved_key = rs.script_folder.replace('\\', "/");
                    let matched = service
                        .script_manager
                        .all_scripts
                        .values()
                        .find(|s| s.path_key().replace('\\', "/") == saved_key)
                        .or_else(|| {
                            service
                                .script_manager
                                .all_scripts
                                .values()
                                .find(|s| s.folder_key == saved_key)
                        })
                        .cloned();

                    match matched {
                        Some(mut script) => {
                            let mut vars = serde_json::from_str::<
                                serde_json::Map<String, serde_json::Value>,
                            >(&rs.variable_info)
                            .unwrap_or_default();
                            if let Some(v) = vars.remove("__line_count") {
                                resume_line_count = v.as_u64().map(|n| n as usize);
                            }
                            script.vars = vars;
                            script.current_chapter_key = rs.current_chapter;
                            script.current_event_process = rs.event_sequence;
                            Some(script)
                        },
                        None => {
                            tracing::warn!(
                                "[SaveAPI] 存档 {} 关联的剧本 '{}' 已不存在，降级为普通读档",
                                save_id,
                                rs.script_folder
                            );
                            None
                        },
                    }
                },
                Ok(None) => None,
                Err(e) => {
                    tracing::warn!("[SaveAPI] 读取剧本进度失败，降级为普通读档: {}", e);
                    None
                },
            },
            None => None,
        };

    // 3. 获取台词列表
    let mut line_list = SaveRepo::get_gameline_list(db, save_id)
        .await
        .map_err(|e| format!("读取台词失败: {}", e))?;

    if let Some(n) = resume_line_count {
        let keep = n.min(line_list.len());
        line_list.truncate(keep);
    }

    // 4. 获取主角 role_id
    let main_role_id = save_model
        .main_role_id
        .ok_or_else(|| "存档中未记录主角信息".to_string())?;

    // 5. 构建 PromptOptions
    let app_config = AppConfig::load(&app).unwrap_or_default();
    let prompt_options = PromptOptions::from_config(&app_config);

    // 6b. 恢复本存档使用的玩家角色；必须放在 `init_game_status` 之前。
    // 老存档没有绑定记录时回落到主身份，再没有就保持开局引导解析出的身份。
    let data_dir = crate::api::data_dir();
    let fallback_player_role_id = if save_model.player_role_id.is_none() {
        let store = IdentityStore::new(&data_dir);
        match store.primary_identity() {
            Some(card) => RoleRepo::get_role_by_identity_id(db, &card.id)
                .await
                .ok()
                .flatten()
                .map(|role| role.id),
            None => None,
        }
    } else {
        None
    };
    let player_role_id = save_model.player_role_id.or(fallback_player_role_id);

    service
        .init_game_status(Some(main_role_id), prompt_options)
        .await
        .map_err(|e| format!("初始化游戏状态失败: {}", e))?;

    // 开局引导会优先按角色目录的默认身份装配；读档必须以存档绑定为准，
    // 这里在载入台词前把本局身份覆盖回来，后续快照/好感度按这个身份解析。
    if let Some(role_id) = player_role_id {
        // 身份卡 prompt 为空时，沿用角色卡里抽出的「我的设定」，与开局引导的兜底一致。
        let fallback_prompt = {
            let gs = service.game_status.lock().await;
            gs.role_manager
                .get_loaded(main_role_id)
                .map(|role| {
                    let (_, extracted) = crate::utils::prompt::extract_player_setting(
                        role.settings.system_prompt.as_deref().unwrap_or_default(),
                    );
                    extracted.unwrap_or_default()
                })
                .unwrap_or_default()
        };
        let mut gs = service.game_status.lock().await;
        crate::ai_service::game_system::player_identity::bootstrap::apply_player_role(
            &mut gs,
            db,
            &data_dir,
            role_id,
            fallback_prompt,
        )
        .await
        .map_err(|e| format!("恢复存档玩家角色失败: {e}"))?;
    }

    let _ = service
        .restore_memory_banks(save_id)
        .await
        .map_err(|e| eprintln!("[SAVE_WARN] 恢复记忆库失败: {}", e));

    let baseline_hash = auto_save::hash_of_real_lines(&line_list);
    service
        .load_lines(line_list, main_role_id, Some(save_id))
        .await
        .map_err(|e| format!("载入台词失败: {}", e))?;

    // 8. 恢复 GameStatus 快照；先把旧身份键迁移成角色 id。
    let mut snapshot: GameStatusSnapshot =
        serde_json::from_str(&save_model.status).unwrap_or_default();
    let identity_to_role: std::collections::HashMap<String, i32> = RoleRepo::get_player_roles(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|role| role.identity_id.map(|id| (id, role.id)))
        .collect();
    let folder_to_role: std::collections::HashMap<String, i32> = {
        use crate::db::entities::role::{self, RoleType};
        use sea_orm::entity::prelude::*;
        role::Entity::find()
            .filter(role::Column::RoleType.is_in([RoleType::Main, RoleType::Npc]))
            .all(db)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|role| role.resource_folder.map(|folder| (folder, role.id)))
            .collect()
    };
    if crate::ai_service::game_system::player_identity::runtime_relations::migrate_legacy_vars(
        &mut snapshot.global_variables,
        &identity_to_role,
        &folder_to_role,
    ) && let Ok(snapshot_json) = serde_json::to_string(&snapshot)
        && let Err(e) = SaveRepo::update_save_status(db, save_id, &snapshot_json).await
    {
        tracing::warn!("回写旧档身份键失败: {e}");
    }
    service.game_status.lock().await.apply_snapshot(&snapshot);

    {
        let mut gs = service.game_status.lock().await;
        gs.script_status = resume_script.clone();
        // 读档后玩家位置从头开始由前端重新推送，旧锚点属于上一局，必须清掉
        gs.player_read_anchor = None;
    }

    // 10. 返回前端初始化数据
    let result = build_web_init_data(&service, &app).await?;
    drop(service);
    // 续跑引擎必须在释放 ai_service 锁之后启动（spawn 内部会再锁 ai_service）
    if let Some(script) = resume_script {
        crate::api::script::spawn_script_execution(app.clone(), script).await;
    }
    state
        .auto_save_manager
        .lock()
        .await
        .set_baseline(baseline_hash);
    crate::achievements::spawn_unlock(&app, "save_loaded");
    Ok(result)
}

#[tauri::command]
pub async fn update_save(
    app: AppHandle,
    save_id: i32,
    screenshot_path: Option<String>,
    player_chapter: Option<String>,
    player_event_index: Option<i32>,
    player_line_count: Option<i32>,
    player_vars_json: Option<String>,
    player_current_line: Option<String>,
    player_background: Option<String>,
    player_present_role_ids: Option<Vec<i32>>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let db = &state.db;

    let mut service = state.ai_service.lock().await;
    let mut anchor = anchor_from_params(
        player_chapter,
        player_event_index,
        player_line_count,
        player_vars_json,
        player_current_line,
        player_background,
        player_present_role_ids,
    );

    // 1. 校验存档存在
    SaveRepo::get_save_by_id(db, save_id)
        .await
        .map_err(|e| format!("查询存档失败: {}", e))?
        .ok_or_else(|| format!("存档 {} 不存在", save_id))?;

    // 复制截图到 screenshots 目录
    if let Some(ref path) = screenshot_path {
        let _ = save_screenshot_file(save_id, path).await;
    }

    let (mut lines, has_script, director_source, generation) = {
        let gs = service.game_status.lock().await;
        (
            gs.line_list.clone(),
            gs.script_status.is_some(),
            gs.active_save_id,
            gs.session_generation,
        )
    };
    let baseline_hash = auto_save::hash_of_real_lines(&lines);

    // 只落库玩家已读到的台词：引擎预生成的未读台词不进存档，
    // 否则存档列表预览会剧透，读档时还得再截一次。
    if has_script && let Some(anchor) = anchor.as_mut() {
        anchor.truncate_to_read_position(&mut lines);
    }

    // 2. 同步台词（智能 diff）
    let synced_ids = SaveRepo::sync_lines(db, save_id, &lines, false)
        .await
        .map_err(|e| format!("同步台词失败: {}", e))?;

    {
        let mut gs = service.game_status.lock().await;
        if let Err(e) = gs.rebind_letters(db, save_id).await {
            tracing::warn!("存档信纸同步失败: {e}");
        }
        gs.active_save_id = Some(save_id);
        SaveRepo::bind_line_ids(&mut gs.line_list, &synced_ids);
    }

    // 4. 更新 GameStatus 快照（画面按玩家位置覆盖，避免存下引擎预生成跑到的背景/在场人物）
    let mut snapshot = service.game_status.lock().await.to_snapshot();
    if let Some(anchor) = anchor.as_ref() {
        if let Some(bg) = anchor.background.as_ref() {
            snapshot.background = bg.clone();
        }
        if let Some(ids) = anchor.present_role_ids.as_ref() {
            snapshot.present_role_ids = ids.clone();
        }
    }
    let snapshot_json =
        serde_json::to_string(&snapshot).map_err(|e| format!("序列化状态失败: {}", e))?;
    SaveRepo::update_save_status(db, save_id, &snapshot_json)
        .await
        .map_err(|e| format!("保存状态失败: {}", e))?;

    // 5. 持久化 MemoryBank
    let wrote_notes = service
        .persist_memory_banks(save_id)
        .await
        .map_err(|e| format!("保存记忆库失败: {}", e))?;
    if wrote_notes {
        crate::achievements::spawn_unlock(&app, "memory_triggered");
    }

    // 6. 持久化剧本状态
    let script_status_snapshot = service.game_status.lock().await.script_status.clone();
    match script_status_snapshot {
        Some(script_status) => {
            let (script_folder, chapter, event_index, vars_json) =
                resolve_script_progress(&script_status, anchor.as_ref());
            let _ = SaveRepo::upsert_running_script(
                db,
                save_id,
                &script_folder,
                &vars_json,
                &chapter,
                event_index,
            )
            .await
            .map_err(|e| eprintln!("[SAVE_WARN] update_save: 保存剧本状态失败: {}", e));
        },
        None => {
            // 当前无剧本在跑：清掉该存档早年关联的旧进度行，避免读档误续跑已结束的剧本
            if let Err(e) = SaveRepo::clear_running_script(db, save_id).await {
                eprintln!("[SAVE_WARN] update_save: 清理旧剧本状态失败: {}", e);
            }
        },
    }

    drop(service);
    persist_director(&state, director_source, generation, save_id).await;
    state
        .auto_save_manager
        .lock()
        .await
        .set_baseline(baseline_hash);

    Ok(())
}

/// 把当前局面的导演会话写入目标存档；失败只告警，不影响存档主流程。
async fn persist_director(
    state: &AppState,
    source_save_id: Option<i32>,
    generation: u64,
    target_save_id: i32,
) {
    let Some(core) = state.god_agent.clone() else {
        return;
    };
    if let Err(e) = core
        .director
        .persist_for_game(&state.db, source_save_id, generation, target_save_id)
        .await
    {
        tracing::warn!("[Director] 导演会话落档失败: {e}");
    }
}

/// 前端推送玩家实际阅读位置（章节/事件下标/台词条数/变量/当前台词/画面）。
/// 自动存档与快照据此记录恢复点，避免写入引擎预生成跑到的位置。
#[tauri::command]
pub async fn update_read_anchor(
    app: AppHandle,
    chapter: String,
    event_index: i32,
    line_count: i32,
    vars_json: String,
    current_line: Option<String>,
    background: Option<String>,
    present_role_ids: Option<Vec<i32>>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let service = state.ai_service.lock().await;
    let mut gs = service.game_status.lock().await;

    // 无剧本在跑时锚点无意义，丢弃，避免残留到下一局
    let Some(script_key) = gs
        .script_status
        .as_ref()
        .map(|s| s.path_key().replace('\\', "/"))
    else {
        return Ok(());
    };

    gs.player_read_anchor = Some(PlayerReadAnchor {
        script_key,
        chapter,
        event_index,
        line_count,
        vars: serde_json::from_str(&vars_json).unwrap_or_default(),
        current_line: current_line.filter(|s| !s.trim().is_empty()),
        background,
        present_role_ids,
    });
    Ok(())
}

#[tauri::command]
pub async fn delete_save(app: AppHandle, save_id: i32) -> Result<(), String> {
    let state = app.state::<AppState>();
    let db = &state.db;

    let service = state.ai_service.lock().await;

    // 1. 删除 MemoryBank
    SaveRepo::delete_memory_banks_by_save(db, save_id)
        .await
        .map_err(|e| format!("删除记忆库失败: {}", e))?;

    // 2. 删除 running_script 关联（若有）
    if let Ok(Some(save_model)) = SaveRepo::get_save_by_id(db, save_id).await
        && let Some(rs_id) = save_model.running_script_id
    {
        let _ = SaveRepo::delete_running_script(db, rs_id).await;
    }

    // 删除关联的截图文件
    let screenshot_path = super::data_dir()
        .join("screenshots")
        .join(format!("{}.png", save_id));
    if screenshot_path.exists() {
        let _ = std::fs::remove_file(screenshot_path);
    }

    // 3. 删除存档（级联删除关联的 line / line_perception）
    let deleted = SaveRepo::delete_save(db, save_id)
        .await
        .map_err(|e| format!("删除存档失败: {}", e))?;

    if !deleted {
        return Err(format!("存档 {} 不存在", save_id));
    }

    // 4. 若当前活跃存档是被删除的，清除标记与内存副本
    {
        let mut gs = service.game_status.lock().await;
        if gs.active_save_id == Some(save_id) {
            gs.active_save_id = None;
            gs.letters.clear();
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn update_save_title(app: AppHandle, save_id: i32, title: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let db = &state.db;
    SaveRepo::update_save_title(db, save_id, &title)
        .await
        .map_err(|e| format!("修改存档名称失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub async fn save_screenshot(save_id: i32, screenshot_path: String) -> Result<(), String> {
    save_screenshot_file(save_id, &screenshot_path).await
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub async fn capture_main_window_screenshot(app: AppHandle) -> Result<String, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;

    let hwnd = window
        .hwnd()
        .map_err(|e| format!("获取窗口句柄失败: {}", e))?;

    // HWND.0 → *mut c_void → usize → u32（Windows 句柄是 32 位值）
    let id = hwnd.0 as usize as u32;

    let image = tauri_plugin_screenshots::windows::capture_own_window(id)?;

    let temp_dir = std::env::temp_dir();
    let temp_path = temp_dir.join(format!("lingchat_screenshot_{}.png", std::process::id()));
    image
        .save(&temp_path)
        .map_err(|e| format!("保存截图失败: {}", e))?;

    tracing::info!(
        "[capture_main_window_screenshot] Captured → {}",
        temp_path.display()
    );
    Ok(temp_path.to_string_lossy().to_string())
}

/// 非 Windows 平台的占位实现（该命令始终可注册，但在非 Windows 上返回错误）。
#[cfg(not(target_os = "windows"))]
#[tauri::command]
pub async fn capture_main_window_screenshot(_app: AppHandle) -> Result<String, String> {
    Err("capture_main_window_screenshot is only available on Windows".to_string())
}
