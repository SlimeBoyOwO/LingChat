use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::ai_service::message_system::generator::GeneratorSource;

/// 处理以 "/" 开头的调试指令（仅在后端日志输出，不发往前端）。
pub(super) async fn handle_debug_command(app: &AppHandle, text: &str) -> Result<(), String> {
    match text {
        "/查看记忆" => {
            let state = app.state::<AppState>();
            let svc = state.ai_service.lock().await;
            let gs = svc.game_status.lock().await;

            let current_id = match gs.current_role_id {
                Some(id) => id,
                None => {
                    tracing::warn!("没有当前绑定的角色。");
                    return Ok(());
                },
            };

            let role = match gs.role_manager.get_loaded(current_id) {
                Some(r) => r,
                None => {
                    tracing::warn!("角色 ID {} 未加载。", current_id);
                    return Ok(());
                },
            };

            tracing::info!(
                "=== 角色记忆 [{}] (role_id={}) ===",
                role.display_name.as_deref().unwrap_or("未知"),
                current_id
            );

            for msg in &role.memory {
                tracing::info!("[{}] {}", msg.role, msg.content);
                // 工具调用与调用 ID 是消息的另一半：只打正文的话，历史里会出现
                // 「有工具结果却没有谁发起的调用」，排查工具链路时完全对不上。
                if let Some(calls) = &msg.tool_calls {
                    let calls = calls
                        .iter()
                        .map(|call| format!("{}({})", call.function.name, call.function.arguments))
                        .collect::<Vec<_>>()
                        .join("; ");
                    tracing::info!("  工具调用: {calls}");
                }
                if let Some(id) = &msg.tool_call_id {
                    tracing::info!("  对应调用: {id}");
                }
            }
        },
        "/查看台词" => {
            let state = app.state::<AppState>();
            let svc = state.ai_service.lock().await;
            let gs = svc.game_status.lock().await;

            tracing::info!("=== 台词列表（共 {} 条）===", gs.line_list.len());

            for (i, line) in gs.line_list.iter().enumerate() {
                let name = line.base.display_name.as_deref().unwrap_or("未知");
                let emotion = line
                    .base
                    .original_emotion
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("【{}】", v))
                    .unwrap_or_default();
                let content = &line.base.content;
                let tts = line
                    .base
                    .tts_content
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("<{}>", v))
                    .unwrap_or_default();
                let action = line
                    .base
                    .action_content
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("（{}）", v))
                    .unwrap_or_default();

                tracing::info!("[{}] {} : {}{}{}{}", i, name, emotion, content, tts, action);
            }
        },
        // 与 /查看记忆 的区别：那边看的是记忆构建器的产物（多条 system 各自独立），
        // 这边看的是 provider 真正交给适配器的请求——所有 system 已被合并成一条，
        cmd if cmd.starts_with("/查看原始记忆") => {
            let limit = cmd
                .trim_start_matches("/查看原始记忆")
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0);
            let recent = crate::utils::llm_call_logger::recent_request_summaries();
            if recent.is_empty() {
                tracing::warn!("还没有发出过 LLM 请求（或当前 provider 未走 genai 通道）。");
                return Ok(());
            }

            let total = recent.len();
            let shown = limit.unwrap_or(total).min(total);
            tracing::info!("=== 原始请求历史：共 {total} 条（最新在前），本次输出 {shown} 条 ===");
            for (i, summary) in recent.iter().take(shown).enumerate() {
                tracing::info!("--- [{}/{}] ---\n{}", i + 1, total, summary);
            }
        },
        "/查看注册工具" => {
            let state = app.state::<AppState>();
            let definitions = state.tool_registry.definitions();
            tracing::info!("=== 已注册工具（共 {} 个）===", definitions.len());
            for def in &definitions {
                let purpose = def.function.description.lines().next().unwrap_or("").trim();
                tracing::info!("- {}：{}", def.function.name, purpose);
            }
        },
        "/查看所有工具" => {
            let Some(role_name) = debug_role_name(app).await else {
                tracing::warn!("没有当前绑定的角色。");
                return Ok(());
            };
            let state = app.state::<AppState>();
            let allowed = state
                .tool_registry
                .allowed_tools(GeneratorSource::UserChat, role_name.as_deref());
            let mut names: Vec<&String> = allowed.iter().collect();
            names.sort();
            tracing::info!(
                "=== 当前角色可用的全部工具（自由聊天场景，共 {} 个）===",
                names.len()
            );
            for name in names {
                tracing::info!("- {name}");
            }
        },
        "/查看推荐工具" => {
            let Some(role_name) = debug_role_name(app).await else {
                tracing::warn!("没有当前绑定的角色。");
                return Ok(());
            };
            let state = app.state::<AppState>();
            let activated = state.tool_rag.activated_tools(role_name.as_deref());
            let pending = {
                let svc = state.ai_service.lock().await;
                let gs = svc.game_status.lock().await;
                gs.pending_tool_hint().map(|names| names.to_vec())
            };
            tracing::info!(
                "=== 工具推荐 [{}]（缓存容量 {} 个，不含常驻工具）===",
                role_name.as_deref().unwrap_or("未知"),
                state.tool_rag.capacity()
            );
            tracing::info!(
                "Tool RAG 激活缓存（共 {} 个，最近激活在前）: {}",
                activated.len(),
                if activated.is_empty() {
                    "无".to_string()
                } else {
                    activated.join(", ")
                }
            );
            tracing::info!(
                "下一轮暂存的回复后推荐: {}",
                match pending {
                    Some(names) => names.join(", "),
                    None => "无".to_string(),
                }
            );
            match state.tool_rag.last_probe() {
                Some((query, scores)) => {
                    tracing::info!("最近一次静默检索: {query}");
                    for (name, score) in scores {
                        tracing::info!("  - {name}: {score:.3}");
                    }
                },
                None => tracing::info!("还没有跑过静默检索（或嵌入引擎未启用）"),
            }
        },
        other if other.starts_with('/') => {
            tracing::warn!(
                "未知调试指令: {}。可用指令: /查看记忆, /查看原始记忆, /查看台词, /查看注册工具, /查看所有工具, /查看推荐工具",
                other
            );
        },
        _ => unreachable!(),
    }
    Ok(())
}

/// 调试指令用：当前角色的显示名。外层 None 表示没有当前角色。
async fn debug_role_name(app: &AppHandle) -> Option<Option<String>> {
    let state = app.state::<AppState>();
    let svc = state.ai_service.lock().await;
    let mut gs = svc.game_status.lock().await;
    let role_id = gs.current_role_id?;
    Some(
        gs.get_role(&state.db, role_id)
            .await
            .ok()
            .and_then(|role| role.display_name.clone()),
    )
}
