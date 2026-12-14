//! 导演会话与持久化。

use std::sync::Arc;

use chrono::Local;
use sea_orm::DatabaseConnection;
use tokio_util::sync::CancellationToken;

use crate::ai_service::game_system::game_status::GameStatus;
use crate::ai_service::llm::{LlmClient, LlmSlot};
use crate::ai_service::skill_agent::db as history;
use crate::ai_service::tools::registry::ToolRegistry;
use crate::ai_service::types::LlmMessage;

use super::run::{RunRequest, run};
use super::session::{conversation_of, load_messages, write_messages};
use super::{DirectorAgentEvent, DirectorContext, DirectorMessage};

pub struct DirectorAgent {
    pub llm: LlmSlot,
    pub registry: Arc<ToolRegistry>,
}

impl DirectorAgent {
    pub fn new(llm: LlmSlot) -> Self {
        Self {
            llm,
            registry: Arc::new(super::tools::director_registry()),
        }
    }
}

/// 接纳和登记任务在同一次状态更新内完成。仅相同请求可提交收尾结果。
pub struct ActiveTurn {
    pub id: String,
    pub cancel: CancellationToken,
    pub(super) task: Option<tauri::async_runtime::JoinHandle<()>>,
    /// 同一时刻只等待当前步骤。零表示等待普通聊天空闲。
    pub(super) pending: Option<(usize, tokio::sync::oneshot::Sender<Result<(), String>>)>,
}

impl Drop for ActiveTurn {
    fn drop(&mut self) {
        // 正常收尾和上下文失效都要唤醒等待者。
        self.cancel.cancel();
    }
}

#[derive(Default)]
pub struct DirectorSession {
    save_id: Option<i32>,
    conversation_id: Option<i32>,
    /// 另存失败时保留完整历史，重试必须覆盖目标档，不能把新回复追加回原档。
    replace_history: bool,
    pub messages: Vec<DirectorMessage>,
    pub last_context: Option<DirectorContext>,
    pub active: Option<ActiveTurn>,
    /// 到期后保留至下一次成功接纳，取消或重新配置时清除。
    pub deferred_wake: bool,
    receipts: std::collections::VecDeque<String>,
}

impl DirectorSession {
    /// 同一播放完成通知可在断线后重送，调度只消费一次。
    pub fn confirm_playback(&mut self, id: String) -> bool {
        if self.receipts.contains(&id) {
            return false;
        }
        if self.receipts.len() == 32 {
            self.receipts.pop_front();
        }
        self.receipts.push_back(id);
        true
    }

    pub fn invalidate(&mut self) {
        self.receipts.clear();
        self.active = None;
        self.deferred_wake = false;
        self.last_context = None;
    }

    pub fn detach(&mut self) {
        self.replace_history = false;
        self.save_id = None;
        self.conversation_id = None;
        for message in &mut self.messages {
            message.id = 0;
        }
    }

    /// 把会话同步到当前存档。None 到 Some 是常态路径：自动存档会在自由对话里建档。
    pub async fn sync_save(
        &mut self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
    ) -> Result<(), String> {
        if self.save_id == save_id {
            return Ok(());
        }
        self.save_pending(db).await?;
        let conversation_id = match save_id {
            Some(id) => conversation_of(db, id).await?,
            None => None,
        };
        let messages = match conversation_id {
            Some(id) => load_messages(db, id).await?,
            None => Vec::new(),
        };
        self.last_context = None;
        self.save_id = save_id;
        self.conversation_id = conversation_id;
        self.messages = messages;
        Ok(())
    }

    /// 保存到另一个档位时复制当前导演会话，覆盖目标档的旧导演线。
    pub async fn copy_to_save(
        &mut self,
        db: &DatabaseConnection,
        source: Option<i32>,
        save_id: i32,
    ) -> Result<(), String> {
        if source != Some(save_id) {
            self.sync_save(db, source).await?;
            self.save_id = Some(save_id);
            self.conversation_id = None;
            self.replace_history = true;
        }
        self.save_pending(db).await.map(|_| ())
    }

    async fn replace_messages(
        &mut self,
        db: &DatabaseConnection,
        save_id: i32,
    ) -> Result<(), String> {
        if self.messages.is_empty() {
            if let Some(id) = conversation_of(db, save_id).await? {
                history::clear_messages(db, id).await?;
            }
            return Ok(());
        }
        let id = history::get_or_create_director_conversation(db, save_id).await?;
        write_messages(db, id, &mut self.messages, true).await?;
        self.conversation_id = Some(id);
        Ok(())
    }

    pub fn persistence_error(&self) -> Option<String> {
        (self.replace_history
            || self.conversation_id.is_some() && self.messages.last().is_some_and(|m| m.id == 0))
        .then(|| "导演回复尚未保存，内容暂留内存，下次发送时重试，请暂勿关闭应用".into())
    }

    pub async fn begin_turn(
        &mut self,
        db: &DatabaseConnection,
        save_id: Option<i32>,
        text: &str,
    ) -> Result<(String, i32), String> {
        if self.active.is_some() {
            return Err("导演正在生成回复，请稍候".into());
        }
        self.sync_save(db, save_id).await?;
        self.save_pending(db).await?;
        let request_id = uuid::Uuid::new_v4().to_string();
        let mut user = DirectorMessage {
            id: 0,
            role: "user".to_owned(),
            content: text.to_owned(),
            reasoning: None,
            tool_calls: None,
            tool_call_id: None,
            created_at: Local::now().naive_local().to_string(),
        };
        if let Some(active) = self.save_id {
            let id = history::get_or_create_director_conversation(db, active).await?;
            write_messages(db, id, std::slice::from_mut(&mut user), false).await?;
            self.conversation_id = Some(id);
        }
        let user_id = user.id;
        self.messages.push(user);
        self.deferred_wake = false;
        Ok((request_id, user_id))
    }

    pub async fn clear(&mut self, db: &DatabaseConnection) -> Result<(), String> {
        if self.active.is_some() {
            return Err("导演正在生成回复，请稍候".into());
        }
        if let Some(id) = self.conversation_id {
            history::clear_messages(db, id).await?;
        }
        self.messages.clear();
        self.save_pending(db).await?;
        self.last_context = None;
        self.deferred_wake = false;
        Ok(())
    }

    /// 在同一次游戏状态加锁期间登记请求，避免停止操作错过刚启动的任务。
    pub fn start(
        &mut self,
        gs: Arc<tokio::sync::Mutex<GameStatus>>,
        db: DatabaseConnection,
        llm: Arc<LlmClient>,
        request: RunRequest,
    ) {
        self.active = Some(ActiveTurn {
            id: request.request_id.clone(),
            cancel: request.cancel.clone(),
            task: Some(tauri::async_runtime::spawn(Self::run_chat(
                gs, db, llm, request,
            ))),
            pending: None,
        });
    }

    /// 只取出任务句柄，调用方释放游戏状态锁后再等待落库。
    pub fn stop(&mut self, id: Option<&str>) -> Option<tauri::async_runtime::JoinHandle<()>> {
        if id.is_some_and(|id| self.active.as_ref().is_none_or(|turn| turn.id != id)) {
            return None;
        }
        self.deferred_wake = false;
        let turn = self.active.as_mut()?;
        turn.cancel.cancel();
        turn.task.take()
    }

    async fn run_chat(
        gs: Arc<tokio::sync::Mutex<GameStatus>>,
        db: DatabaseConnection,
        llm: Arc<LlmClient>,
        request: RunRequest,
    ) {
        let channel = request.channel.clone();
        let id = request.request_id.clone();
        let outcome = run(&llm, request).await;
        let mut gs = gs.lock().await;
        if gs.director.active.as_ref().is_none_or(|turn| turn.id != id) {
            return;
        }
        gs.director.active = None;
        let message_id = gs.director.finish_turn(&db, outcome.messages).await;
        if outcome.cancelled {
            let _ = channel.send(DirectorAgentEvent::Status {
                content: "已停止生成".to_string(),
            });
        }
        match (outcome.error, message_id) {
            (Some(message), result) => {
                let message = match result {
                    Ok(_) => message,
                    Err(error) => format!("{message}；{error}"),
                };
                let _ = channel.send(DirectorAgentEvent::Error { message });
            },
            (None, Err(message)) => {
                let _ = channel.send(DirectorAgentEvent::Error { message });
            },
            (None, Ok(message_id)) => {
                let _ = channel.send(DirectorAgentEvent::Done {
                    final_text: outcome.content,
                    message_id,
                });
            },
        }
    }

    pub async fn save_pending(&mut self, db: &DatabaseConnection) -> Result<i32, String> {
        if self.replace_history
            && let Some(save_id) = self.save_id
        {
            self.replace_messages(db, save_id).await?;
            self.replace_history = false;
            return Ok(self.messages.last().map_or(0, |m| m.id));
        }
        let Some(id) = self.conversation_id else {
            return Ok(0);
        };
        // 未提交的消息仅存在于末尾，事务成功后才回填数据库编号。
        let start = self
            .messages
            .iter()
            .rposition(|m| m.id != 0)
            .map_or(0, |i| i + 1);
        if start == self.messages.len() {
            return Ok(0);
        }
        write_messages(db, id, &mut self.messages[start..], false)
            .await
            .map_err(|e| format!("导演回复尚未保存，内容保留在当前会话，下次发送时重试：{e}"))?;
        Ok(self.messages.last().unwrap().id)
    }

    async fn finish_turn(
        &mut self,
        db: &DatabaseConnection,
        messages: Vec<(LlmMessage, Option<String>)>,
    ) -> Result<i32, String> {
        for (message, reasoning) in messages {
            self.messages.push(DirectorMessage {
                id: 0,
                role: message.role,
                content: message.content,
                reasoning,
                tool_calls: message.tool_calls,
                tool_call_id: message.tool_call_id,
                created_at: Local::now().naive_local().to_string(),
            });
        }
        self.save_pending(db).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::managers::save_repo::SaveRepo;
    use crate::migration::Migrator;
    use sea_orm::Database;
    use sea_orm_migration::MigratorTrait;

    #[tokio::test]
    async fn 首存及另存重绑后回复只写入当前档() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("director_copy.db");
        let db = Database::connect(format!("sqlite:{}?mode=rwc", path.display()))
            .await
            .unwrap();
        Migrator::up(&db, None).await.unwrap();
        let save = SaveRepo::create_save(&db, "副本").await.unwrap();
        use crate::ai_service::game_system::role_manager::GameRoleManager;
        let mut gs = GameStatus::new(GameRoleManager::new(
            dir.path().into(),
            db.clone(),
            Default::default(),
            Default::default(),
            None,
            false,
            10,
            20,
            Default::default(),
            false,
        ));
        gs.director
            .begin_turn(&db, None, "保留的对话")
            .await
            .unwrap();
        assert!(gs.director.confirm_playback("first".into()));
        gs.bind_save(&db, save.id).await;
        let copy = SaveRepo::create_save(&db, "另存").await.unwrap();
        gs.director.deferred_wake = true;
        let invalid = Database::connect("sqlite::memory:").await.unwrap();
        gs.bind_save(&invalid, copy.id).await;
        assert_eq!(gs.active_save_id, Some(copy.id));
        assert!(gs.director.persistence_error().is_some());
        assert!(!gs.director.confirm_playback("first".into()));
        let director = &mut gs.director;
        assert!(director.deferred_wake);
        assert!(
            director
                .finish_turn(
                    &invalid,
                    vec![(LlmMessage::assistant("回复".to_owned()), None)]
                )
                .await
                .is_err()
        );
        assert!(director.persistence_error().is_some());
        director.save_pending(&db).await.unwrap();
        director.save_pending(&db).await.unwrap();
        let mut loaded = DirectorSession::default();
        loaded.sync_save(&db, Some(save.id)).await.unwrap();
        assert_eq!(loaded.messages.len(), 1);
        loaded.sync_save(&db, Some(copy.id)).await.unwrap();
        assert_eq!(loaded.messages.len(), 2);
        assert!(loaded.messages[0].tool_call_id.is_none());
        assert!(!loaded.deferred_wake && loaded.active.is_none());
        gs.unbind_save();
        assert!(gs.active_save_id.is_none());
        assert_eq!(gs.director.messages.len(), 2);
        gs.advance_context();
        assert!(gs.director.receipts.is_empty() && !gs.director.deferred_wake);
    }
}
