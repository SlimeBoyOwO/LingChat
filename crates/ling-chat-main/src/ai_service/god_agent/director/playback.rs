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

pub(super) struct StageLease<'a> {
    request: &'a RunRequest,
    pub completed: bool,
}

impl<'a> StageLease<'a> {
    pub async fn acquire(request: &'a RunRequest) -> Result<Self, String> {
        let lease = Self {
            request,
            completed: false,
        };
        lease.play(0, Vec::new()).await?;
        Ok(lease)
    }

    fn emit(&self, phase: &'static str, step: usize, events: Vec<Value>) -> Result<(), String> {
        self.request
            .channel
            .send(DirectorAgentEvent::Stage {
                id: self.request.request_id.clone(),
                generation: self.request.generation,
                phase,
                step,
                events,
                cancelled: phase == "release" && !self.completed,
            })
            .map_err(|e| e.to_string())
    }

    pub async fn play(&self, step: usize, events: Vec<Value>) -> Result<(), String> {
        let (tx, rx) = oneshot::channel();
        let game = game_status_handle(&self.request.app).await;
        {
            let mut gs = game.lock().await;
            let turn = gs
                .director
                .active
                .as_mut()
                .filter(|t| t.id == self.request.request_id && !t.cancel.is_cancelled())
                .ok_or("演出已取消")?;
            turn.pending = Some((step, tx));
        }
        // 等待主窗口期间释放游戏状态锁，允许停止、读档和普通聊天。
        self.emit(if step == 0 { "prepare" } else { "play" }, step, events)?;
        tokio::select! {
            biased;
            _ = self.request.cancel.cancelled() => Err("演出已取消".into()),
            result = rx => result.map_err(|_| "演出已结束")?,
            _ = tokio::time::sleep(Duration::from_secs(600)) => Err("未收到主窗口播放确认".into()),
        }
    }
}

impl Drop for StageLease<'_> {
    fn drop(&mut self) {
        let _ = self.emit("release", 0, Vec::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn 迟到与错阶段回执不能结束当前插播() {
        let (tx, rx) = oneshot::channel();
        let mut turn = ActiveTurn {
            id: "current".into(),
            cancel: Default::default(),
            task: None,
            pending: Some((2, tx)),
        };
        assert!(turn.acknowledge("old", 2, None).is_err());
        assert!(turn.acknowledge("current", 1, None).is_err());
        turn.acknowledge("current", 2, Some("素材加载失败".into()))
            .unwrap();
        assert_eq!(rx.await.unwrap(), Err("素材加载失败".into()));
        assert!(turn.acknowledge("current", 2, None).is_err());
    }
}
