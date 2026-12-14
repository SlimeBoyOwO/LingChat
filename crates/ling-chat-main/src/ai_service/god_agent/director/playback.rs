//! 短演出随发起它的导演请求结束。主窗口确认上一步播完后，才能改变下一步的现场。

use std::time::Duration;

use serde_json::Value;
use tokio::sync::oneshot;

use super::{DirectorAgentEvent, core::ActiveTurn, run::RunRequest};
use crate::ai_service::tools::game_status_handle;

impl ActiveTurn {
    pub fn acknowledge(
        &mut self,
        id: &str,
        step: usize,
        error: Option<String>,
    ) -> Result<(), String> {
        if self.id != id
            || self
                .pending
                .as_ref()
                .is_none_or(|(expected, _)| *expected != step)
        {
            return Err("插播回执已经失效".into());
        }
        let (_, reply) = self.pending.take().unwrap();
        reply
            .send(error.map_or(Ok(()), Err))
            .map_err(|_| "插播等待已经结束".into())
    }
}

impl RunRequest {
    /// 发送前登记本步回执，等待期间不持有游戏状态锁。
    async fn send_and_wait(&self, step: usize, events: Vec<Value>) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        let game = game_status_handle(&self.app).await;
        {
            let mut gs = game.lock().await;
            let turn = gs
                .director
                .active
                .as_mut()
                .filter(|t| t.id == self.request_id && !t.cancel.is_cancelled())
                .ok_or("演出已取消")?;
            turn.pending = Some((step, tx));
        }
        self.channel
            .send(DirectorAgentEvent::Stage {
                id: self.request_id.clone(),
                generation: self.generation,
                step,
                events,
            })
            .map_err(|e| e.to_string())?;
        tokio::select! {
            biased;
            _ = self.cancel.cancelled() => Err("演出已取消".into()),
            result = rx => result.map_err(|_| "演出已结束")?,
            _ = tokio::time::sleep(Duration::from_secs(600)) => Err("未收到主窗口播放确认".into()),
        }
    }
    /// 首次改变角色或写入台词之前先等空闲，纯环境动作不占用输入。
    pub(super) async fn play_step(
        &self,
        step: usize,
        kind: &str,
        args: &Value,
    ) -> Result<Value, String> {
        if step == 1 {
            let _ = self.channel.send(DirectorAgentEvent::Status {
                content: "等待当前聊天播放结束".into(),
            });
            self.send_and_wait(0, Vec::new()).await?;
        }
        let events = super::event_tools::execute_event(kind, args, &self.app, &self.cancel)
            .await
            .map_err(|e| e.to_string())?;
        if !events.is_empty() {
            self.send_and_wait(step, events).await?;
        }
        Ok(serde_json::json!({"ok":true,"event":kind,"delivered":true}))
    }
}
