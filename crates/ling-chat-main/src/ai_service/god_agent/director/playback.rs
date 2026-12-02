//! 导演插播的舞台占用与主窗口播放回执。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{OwnedMutexGuard, oneshot};
use tokio_util::sync::CancellationToken;

use crate::AppState;

type Receipt = Result<(), String>;

struct Pending {
    parallel: bool,
    reply: Option<(&'static str, oneshot::Sender<Receipt>)>,
}

#[derive(Default)]
pub struct Playback {
    pending: Mutex<std::collections::HashMap<String, Pending>>,
}

impl Playback {
    pub fn is_active(&self) -> bool {
        !self.pending.lock().unwrap().is_empty()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.pending.lock().unwrap().contains_key(id)
    }

    pub fn acknowledge(&self, id: &str, phase: &str, error: Option<String>) -> Result<(), String> {
        let mut pending = self.pending.lock().unwrap();
        let pending = pending
            .get_mut(id)
            .ok_or_else(|| "插播回执已经失效".to_string())?;
        if pending
            .reply
            .as_ref()
            .is_none_or(|(expected, _)| *expected != phase)
        {
            return Err("插播回执阶段不匹配".to_string());
        }
        let (_, reply) = pending.reply.take().unwrap();
        reply
            .send(error.map_or(Ok(()), Err))
            .map_err(|_| "插播等待已经结束".to_string())
    }
}

pub struct StageLease {
    app: AppHandle,
    id: String,
    playback: Arc<Playback>,
    parallel: bool,
    handoff: bool,
    _generation: Option<OwnedMutexGuard<()>>,
}

impl StageLease {
    pub async fn acquire(app: &AppHandle, cancel: &CancellationToken) -> Result<Self, String> {
        Self::prepare(app, cancel, false, false).await
    }

    pub async fn acquire_environment(
        app: &AppHandle,
        cancel: &CancellationToken,
    ) -> Result<Self, String> {
        Self::prepare(app, cancel, true, false).await
    }

    pub async fn handoff(app: &AppHandle, cancel: &CancellationToken) -> Result<Self, String> {
        Self::prepare(app, cancel, false, true).await
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    async fn prepare(
        app: &AppHandle,
        cancel: &CancellationToken,
        parallel: bool,
        handoff: bool,
    ) -> Result<Self, String> {
        let state = app.state::<AppState>();
        let generation = if parallel || handoff {
            None
        } else {
            Some(
                state
                    .generation_lock
                    .clone()
                    .try_lock_owned()
                    .map_err(|_| "角色正在生成回复，请等本轮结束再插入台词".to_string())?,
            )
        };
        let allowed = if parallel {
            super::event_tools::environment_gate_allows(app).await
        } else {
            super::event_tools::gate_allows(app).await
        };
        if !allowed {
            return Err("固定剧本或编辑器试玩期间不能插播".to_string());
        }
        let playback = state
            .god_agent
            .as_ref()
            .ok_or("导演服务不可用")?
            .director
            .playback
            .clone();
        let id = uuid::Uuid::new_v4().to_string();
        {
            let mut pending = playback.pending.lock().unwrap();
            if !parallel && pending.values().any(|item| !item.parallel) {
                return Err("已有导演插播正在播放".to_string());
            }
            pending.insert(
                id.clone(),
                Pending {
                    parallel,
                    reply: None,
                },
            );
        }
        let lease = Self {
            app: app.clone(),
            id,
            playback,
            parallel,
            handoff,
            _generation: generation,
        };
        let reply = lease.request("ready")?;
        lease.emit("prepare", false)?;
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err("已取消，事件未投递".to_string()),
            result = wait_receipt(reply, Duration::from_secs(if handoff { 600 } else { 5 })) => result?,
        }
        Ok(lease)
    }

    fn request(&self, phase: &'static str) -> Result<oneshot::Receiver<Receipt>, String> {
        let (tx, rx) = oneshot::channel();
        let mut pending = self.playback.pending.lock().unwrap();
        let pending = pending.get_mut(&self.id).ok_or("插播已经结束")?;
        pending.reply = Some((phase, tx));
        Ok(rx)
    }

    fn emit(&self, phase: &str, cancelled: bool) -> Result<(), String> {
        self.app
            .emit_to(
                "main",
                "director:stage",
                serde_json::json!({
                    "id": self.id, "phase": phase, "cancelled": cancelled,
                    "parallel": self.parallel,
                    "handoff": self.handoff,
                }),
            )
            .map_err(|e| format!("发送插播信号失败：{e}"))
    }

    pub async fn finish(self, cancel: &CancellationToken) -> Result<(), String> {
        self.flush(cancel).await
    }

    pub async fn flush(&self, cancel: &CancellationToken) -> Result<(), String> {
        let reply = self.request("finished")?;
        self.emit("finish", cancel.is_cancelled())?;
        let wait = wait_receipt(
            reply,
            Duration::from_secs(if self.parallel { 5 } else { 600 }),
        );
        tokio::pin!(wait);
        if cancel.is_cancelled() {
            return tokio::time::timeout(Duration::from_secs(5), &mut wait)
                .await
                .map_err(|_| "停止后未收到播放回执，请检查主窗口".to_string())?;
        }
        tokio::select! {
            result = &mut wait => result,
            _ = cancel.cancelled() => {
                self.emit("cancel", true)?;
                tokio::time::timeout(Duration::from_secs(5), &mut wait).await
                    .map_err(|_| "停止后未收到播放回执，请检查主窗口".to_string())?
            },
        }
    }
}

impl Drop for StageLease {
    fn drop(&mut self) {
        let mut pending = self.playback.pending.lock().unwrap();
        if pending.remove(&self.id).is_some() {
            let _ = self.emit("release", true);
        }
    }
}

async fn wait_receipt(reply: oneshot::Receiver<Receipt>, timeout: Duration) -> Receipt {
    tokio::time::timeout(timeout, reply)
        .await
        .map_err(|_| "主窗口未确认插播状态，不能视为播放成功".to_string())?
        .map_err(|_| "插播回执通道已关闭".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn 环境回执不能结束并行的剧情等待() {
        let playback = Playback::default();
        let (story_tx, mut story_rx) = oneshot::channel();
        let (env_tx, env_rx) = oneshot::channel();
        {
            let mut pending = playback.pending.lock().unwrap();
            pending.insert(
                "story".into(),
                Pending {
                    parallel: false,
                    reply: Some(("finished", story_tx)),
                },
            );
            pending.insert(
                "env".into(),
                Pending {
                    parallel: true,
                    reply: Some(("finished", env_tx)),
                },
            );
        }
        playback.acknowledge("env", "finished", None).unwrap();
        assert!(env_rx.await.unwrap().is_ok());
        assert!(matches!(
            story_rx.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        playback.pending.lock().unwrap().remove("env");
        assert!(playback.is_active());
        playback.acknowledge("story", "finished", None).unwrap();
        assert!(story_rx.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn 迟到与错阶段回执不能结束当前插播() {
        let playback = Playback::default();
        let (tx, rx) = oneshot::channel();
        playback.pending.lock().unwrap().insert(
            "current".into(),
            Pending {
                parallel: false,
                reply: Some(("finished", tx)),
            },
        );
        assert!(playback.acknowledge("old", "finished", None).is_err());
        assert!(playback.acknowledge("current", "ready", None).is_err());
        playback
            .acknowledge("current", "finished", Some("素材加载失败".into()))
            .unwrap();
        assert_eq!(rx.await.unwrap(), Err("素材加载失败".into()));
        assert!(playback.acknowledge("current", "finished", None).is_err());
    }
}
