//! 世界动作：改变舞台状态的后端唯一入口。
//!
//! 切场景与切粒子特效此前在命令、聊天工具、天气同步里各有一份实现，
//! 状态写入、持久化、事件广播抄了多遍。这里只收这三件事；输入解析、
//! 特效名校验等策略仍留在调用方。

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;
use tokio::sync::Mutex;

use crate::AppState;
use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::player_identity::{effective_user_alias, runtime_relations};
use crate::ai_service::game_system::scene_store::SceneStore;
use crate::ai_service::game_system::script_engine::events::known_effects::is_weather_effect;
use crate::ai_service::game_system::status_ops::PromptLine;
use crate::ai_service::types::{LineAttributeExt, LineBase};
use crate::api::data_dir;
use crate::config::AppConfig;
use crate::db::entities::line::LineAttribute;
use crate::utils::prompt::{PromptOptions, PromptRole, sys_prompt_builder_by_settings_with_player};

/// 世界动作广播的事件名。前端仍使用同名字面量，改动需两边同步。
pub const EVENT_SCENE_SWITCH: &str = "scene:switch";
pub const EVENT_AMBIENT_EFFECT: &str = "ambient:effect";
pub const EVENT_CHARACTER_SWITCH: &str = "character:switch";
pub const EVENT_CLOTHES_CHANGED: &str = "character:clothes-changed";

/// 取出共享的 `GameStatus` 句柄。锁顺序与全仓一致：先 `ai_service`，克隆后释放。
async fn game_status_handle(app: &AppHandle) -> Arc<Mutex<GameStatus>> {
    let state = app.state::<crate::AppState>();
    let service = state.ai_service.lock().await;
    service.game_status.clone()
}

/// 切换当前场景；`scene_id` 为 `None` 表示取消场景。
pub async fn switch_scene(app: &AppHandle, scene_id: Option<String>) {
    // 读盘放在锁外
    let scene_info = scene_id
        .as_deref()
        .and_then(|id| SceneStore::new(&data_dir()).find_by_id(id).ok().flatten())
        .map(|scene| crate::api::scene::model_to_info(&scene));
    let background = scene_info.as_ref().and_then(|info| info.background.clone());

    {
        let gs = game_status_handle(app).await;
        let mut gs = gs.lock().await;
        gs.current_scene_id = scene_id.clone();
        // 换了场景，剧本临时背景的记录就此作废
        gs.clear_background_override();
        gs.sync_background_with_scene(background);
    }

    if let Ok(store) = app.store(crate::config::STORE_FILE) {
        let value = match &scene_id {
            Some(id) => serde_json::Value::String(id.clone()),
            None => serde_json::Value::Null,
        };
        store.set(crate::config::session::LAST_SCENE_ID.to_string(), value);
        let _ = store.save();
    }

    let Some(scene) = scene_info else {
        return;
    };
    let payload = serde_json::json!({
        "type": "scene_switch",
        "scene": scene,
    });
    if let Err(e) = app.emit(EVENT_SCENE_SWITCH, &payload) {
        tracing::warn!("emit scene:switch 失败: {e}");
    }
}

/// 粒子特效来源：决定写哪个状态字段、发哪种 payload。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectOrigin {
    /// 用户在设置页手动选择氛围层
    Manual,
    /// 用户在设置页手动选择天气层
    ManualWeather,
    /// 聊天模型调用工具
    Ai,
    /// 导演设置粒子层
    AiParticle,
    /// 导演设置天气层
    AiWeather,
    /// 天气自动同步
    Weather,
}

/// 清空特效的约定值。
fn is_clearing_effect(effect: &str) -> bool {
    matches!(effect, "None" | "none" | "")
}

/// 应用粒子特效。
///
/// 落在哪一层由来源决定：AiParticle/AiWeather 只动各自的层；其余按特效名分流，
/// 天气名进 `weather_effect`，其余进 `background_effect`。清空按来源清对应的层：
/// Ai 清两层，设置页与天气同步只清自己那一层。payload 字段保持各来源原样，前端按字段分流。
pub async fn apply_effect(
    app: &AppHandle,
    origin: EffectOrigin,
    effect: &str,
    duration: Option<f64>,
) {
    let clearing = is_clearing_effect(effect);
    {
        let gs = game_status_handle(app).await;
        let mut gs = gs.lock().await;
        match origin {
            EffectOrigin::AiParticle => {
                gs.background_effect = if clearing { "None" } else { effect }.to_string();
            },
            EffectOrigin::AiWeather => {
                gs.weather_effect = if clearing { "None" } else { effect }.to_string();
            },
            _ => {
                if is_weather_effect(effect) {
                    gs.weather_effect = effect.to_string();
                } else if clearing {
                    match origin {
                        // 前端收到 AI 的清空会同时清两层，后端保持一致
                        EffectOrigin::Ai => {
                            gs.background_effect = "None".to_string();
                            gs.weather_effect = "None".to_string();
                        },
                        // 设置页的「无特效」只作用于各自的层
                        EffectOrigin::Manual => gs.background_effect = effect.to_string(),
                        EffectOrigin::ManualWeather | EffectOrigin::Weather => {
                            gs.weather_effect = effect.to_string()
                        },
                        EffectOrigin::AiParticle | EffectOrigin::AiWeather => unreachable!(),
                    }
                } else {
                    gs.background_effect = effect.to_string();
                }
            },
        }
    }

    let payload = match origin {
        EffectOrigin::Manual => serde_json::json!({
            "type": "ambient_effect",
            "effect": effect,
            "source": "manual",
        }),
        EffectOrigin::Ai => serde_json::json!({
            "type": "ambient_effect",
            "effect": effect,
            "duration": duration,
        }),
        EffectOrigin::AiParticle => serde_json::json!({
            "type": "ambient_effect",
            "effect": effect,
            "duration": duration,
            "layer": "particle",
            "source": "ai",
        }),
        EffectOrigin::AiWeather => serde_json::json!({
            "type": "ambient_effect",
            "effect": effect,
            "duration": duration,
            "layer": "weather",
            "source": "ai",
        }),
        // 带 layer 的广播只改天气层，不动氛围层
        EffectOrigin::ManualWeather => serde_json::json!({
            "type": "ambient_effect",
            "effect": effect,
            "layer": "weather",
        }),
        EffectOrigin::Weather => serde_json::json!({
            "type": "ambient_effect",
            "effect": effect,
            "duration": serde_json::Value::Null,
            "layer": "weather",
        }),
    };
    if let Err(e) = app.emit(EVENT_AMBIENT_EFFECT, &payload) {
        tracing::warn!("emit ambient effect 失败: {e}");
    }
}

/// 角色加入场景的结果。
pub enum JoinSceneOutcome {
    Joined { role_id: i32, name: String },
    AlreadyPresent,
}

/// 角色移出场景的结果。
pub enum LeaveSceneOutcome {
    Left { role_id: i32, name: String },
    NotPresent,
}

/// 把角色加入场景：加载角色、注入人设行、上台、播种好感、重建人设并补入场速写与旁白。
pub async fn join_scene(app: &AppHandle, role_id: i32) -> Result<JoinSceneOutcome, String> {
    if role_id == 0 {
        return Err("无法添加玩家角色 (role_id=0)".to_string());
    }

    let state = app.state::<AppState>();
    let db = &state.db;
    let prompt_options = PromptOptions::from_config(&AppConfig::load(app).unwrap_or_default());
    let game_status = game_status_handle(app).await;

    let role_name = {
        let mut gs = game_status.lock().await;

        if gs.script_status.is_some() {
            return Err("剧本模式下无法手动添加角色到场景".to_string());
        }
        if gs.present_role_ids.contains(&role_id) {
            return Ok(JoinSceneOutcome::AlreadyPresent);
        }

        gs.get_role(db, role_id)
            .await
            .map_err(|e| format!("加载角色失败: {e}"))?;

        let (name, system_prompt) = {
            let role = gs
                .role_manager
                .get_loaded(role_id)
                .ok_or_else(|| "角色未加载".to_string())?;
            let name = role
                .display_name
                .clone()
                .unwrap_or_else(|| format!("角色{role_id}"));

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
            .map_err(|e| format!("添加角色 system prompt 失败: {e}"))?;
        } else {
            tracing::info!("角色 {role_id} 已有 system prompt，跳过重复注入");
        }

        gs.onstage_role(role_id);

        let player_role_id = gs.player.player_role_id;
        gs.seed_player_affection(db, role_id, player_role_id)
            .await
            .map_err(|e| format!("播种好感度失败: {e}"))?;

        crate::ai_service::game_system::player_identity::persona::rebuild_and_refresh(
            &mut gs,
            db,
            prompt_options,
        )
        .await
        .map_err(|e| format!("重建在场角色人设行失败: {e}"))?;

        tracing::info!("角色 {role_id} ({name}) 加入场景");
        name
    };

    {
        let mut gs = game_status.lock().await;
        gs.add_scene_brief_for_role(db, role_id)
            .await
            .map_err(|e| format!("添加入场现场速写失败: {e}"))?;

        let line = PromptLine::new(PromptRole::Narrator, format!("{role_name}加入了对话"))
            .display_name("系统")
            .into_base();
        gs.add_line(db, line)
            .await
            .map_err(|e| format!("添加系统台词失败: {e}"))?;
    }

    crate::achievements::spawn_unlock(app, "multi_character");
    Ok(JoinSceneOutcome::Joined {
        role_id,
        name: role_name,
    })
}

/// 把角色移出场景：退场、必要时切回主角、重建在场人设并补退场旁白。
pub async fn leave_scene(app: &AppHandle, role_id: i32) -> Result<LeaveSceneOutcome, String> {
    if role_id == 0 {
        return Err("无法移除玩家角色 (role_id=0)".to_string());
    }

    let state = app.state::<AppState>();
    let db = &state.db;
    let prompt_options = PromptOptions::from_config(&AppConfig::load(app).unwrap_or_default());
    let game_status = game_status_handle(app).await;

    let (role_name, switched_to) = {
        let mut gs = game_status.lock().await;

        if gs.script_status.is_some() {
            return Err("剧本模式下无法手动让角色退场".to_string());
        }
        if gs.main_role_id == Some(role_id) {
            return Err("无法移除主角".to_string());
        }
        if !gs.present_role_ids.contains(&role_id) {
            return Ok(LeaveSceneOutcome::NotPresent);
        }

        let name = gs
            .role_manager
            .get_loaded(role_id)
            .and_then(|r| r.display_name.clone())
            .unwrap_or_else(|| format!("角色{role_id}"));

        gs.offstage_role(role_id);

        let mut switched_to: Option<(i32, String)> = None;
        if gs.current_role_id == Some(role_id) {
            gs.current_role_id = gs.main_role_id;
            if let Some(main_id) = gs.main_role_id {
                let main_name = gs
                    .role_manager
                    .get_loaded(main_id)
                    .and_then(|r| r.display_name.clone())
                    .unwrap_or_else(|| format!("角色{main_id}"));
                switched_to = Some((main_id, main_name));
            }
        }

        crate::ai_service::game_system::player_identity::persona::rebuild_and_refresh(
            &mut gs,
            db,
            prompt_options,
        )
        .await
        .map_err(|e| format!("重建在场角色人设行失败: {e}"))?;

        tracing::info!("角色 {role_id} ({name}) 退出场景");
        (name, switched_to)
    };

    if let Some((target_id, target_name)) = switched_to {
        let payload = serde_json::json!({
            "type": "character_switch",
            "roleId": target_id,
            "characterName": target_name,
        });
        if let Err(e) = app.emit(EVENT_CHARACTER_SWITCH, &payload) {
            tracing::warn!("emit character:switch 失败: {e}");
        }
    }

    {
        let mut gs = game_status.lock().await;
        let line = PromptLine::new(PromptRole::Narrator, format!("{role_name}离开了对话"))
            .display_name("系统")
            .into_base();
        gs.add_line(db, line)
            .await
            .map_err(|e| format!("添加系统台词失败: {e}"))?;
    }

    Ok(LeaveSceneOutcome::Left {
        role_id,
        name: role_name,
    })
}
