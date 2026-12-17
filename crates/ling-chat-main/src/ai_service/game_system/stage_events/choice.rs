//! 选项事件：展示选项、等待玩家选择并回收结果。

use std::sync::Arc;

use anyhow::{Result, anyhow};
use tauri::AppHandle;
use tokio::sync::{Mutex, oneshot};

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::game_system::script_engine::responses::{
    ChoiceItem, ChoicePayload, event_names::SCRIPT_CHOICE,
};
use crate::ai_service::message_system::events::emit;

#[derive(Debug, Clone)]
pub enum ChoiceOutcome {
    Option { index: usize, text: String },
    FreeInput(String),
}

/// 当前挂起的选择，随游戏状态保存与清理；等待本身不持有游戏状态锁。
pub struct PendingChoice {
    tx: oneshot::Sender<ChoiceOutcome>,
    texts: Vec<Option<String>>,
    allow_free: bool,
}

pub async fn present_choice(
    game_status: &Arc<Mutex<GameStatus>>,
    app: &AppHandle,
    choices: Vec<ChoiceItem>,
    allow_free: bool,
    duration: Option<f64>,
    is_final: bool,
) -> Result<oneshot::Receiver<ChoiceOutcome>> {
    let texts = choices
        .iter()
        .map(|item| (!item.disabled).then(|| item.text.clone()))
        .collect();
    let (tx, rx) = oneshot::channel();
    {
        let mut status = game_status.lock().await;
        if status.pending_input.is_some() {
            return Err(anyhow!("已有事件正在等待玩家输入"));
        }
        if status.pending_choice.is_some() {
            return Err(anyhow!("已有选项正在等待选择"));
        }
        status.pending_choice = Some(PendingChoice {
            tx,
            texts,
            allow_free,
        });
    }

    let payload = ChoicePayload {
        choices,
        allow_free,
        duration,
        is_final: is_final.then_some(true),
    };
    if let Err(error) = emit(app, SCRIPT_CHOICE, &payload) {
        cancel_pending_choice(game_status).await;
        return Err(error);
    }
    Ok(rx)
}

pub async fn has_pending_choice(game_status: &Arc<Mutex<GameStatus>>) -> bool {
    game_status.lock().await.pending_choice.is_some()
}

pub async fn allows_free_choice_input(game_status: &Arc<Mutex<GameStatus>>) -> bool {
    game_status
        .lock()
        .await
        .pending_choice
        .as_ref()
        .is_some_and(|state| state.allow_free)
}

/// 点选某个可选选项。选项文案不唯一时会选中第一个匹配项。
pub async fn resolve_choice(
    game_status: &Arc<Mutex<GameStatus>>,
    choice: &str,
) -> Result<(), String> {
    let mut status = game_status.lock().await;
    let Some(state) = status.pending_choice.as_ref() else {
        return Err("当前没有等待选择的选项".to_string());
    };
    let Some(index) = state
        .texts
        .iter()
        .position(|text| text.as_deref() == Some(choice))
    else {
        return Err("当前选项中没有这个选项".to_string());
    };
    let state = status.pending_choice.take().expect("刚检查过有挂起的选择");
    let text = state.texts[index].clone().unwrap_or_default();
    let _ = state.tx.send(ChoiceOutcome::Option { index, text });
    Ok(())
}

/// 若挂起的选项接受自由输入则转投，否则返回 false。
pub async fn resolve_free_choice(game_status: &Arc<Mutex<GameStatus>>, input: String) -> bool {
    let mut status = game_status.lock().await;
    if !status
        .pending_choice
        .as_ref()
        .is_some_and(|state| state.allow_free)
    {
        return false;
    }
    let Some(state) = status.pending_choice.take() else {
        return false;
    };
    let _ = state.tx.send(ChoiceOutcome::FreeInput(input));
    true
}

pub async fn cancel_pending_choice(game_status: &Arc<Mutex<GameStatus>>) -> bool {
    game_status.lock().await.pending_choice.take().is_some()
}

/// 撤下当前选项。
pub fn emit_choice_cleared(app: &AppHandle) {
    let payload = ChoicePayload {
        choices: Vec::new(),
        allow_free: false,
        duration: Some(0.0),
        is_final: Some(true),
    };
    let _ = emit(app, SCRIPT_CHOICE, &payload);
}
