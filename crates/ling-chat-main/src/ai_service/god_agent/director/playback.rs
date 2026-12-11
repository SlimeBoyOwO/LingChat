//! 导演插播的舞台占用与主窗口播放回执。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{OwnedMutexGuard, oneshot};
use tokio_util::sync::CancellationToken;

use crate::AppState;

pub const STAGE_BUSY: &str = "stage_busy";

type Receipt = Result<(), String>;

struct Pending {
    id: String,
    reply: Option<(String, oneshot::Sender<Receipt>)>,
}

#[derive(Default)]
pub struct Playback {
    pending: Mutex<Option<Pending>>,
}

impl Playback {
    pub fn is_active(&self) -> bool {
        self.pending.lock().unwrap().is_some()
    }

    pub fn acknowledge(&self, id: &str, phase: &str, error: Option<String>) -> Result<(), String> {
        let mut pending = self.pending.lock().unwrap();
        let pending = pending
            .as_mut()
            .filter(|p| p.id == id)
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
    release_choices: bool,
    _generation: Option<OwnedMutexGuard<()>>,
}

impl StageLease {
    pub async fn acquire(app: &AppHandle, cancel: &CancellationToken, request_id: &str) -> Result<Self, String> {
        Self::prepare(app, cancel, false, Some(request_id)).await
    }

    pub async fn acquire_environment(
        app: &AppHandle,
        cancel: &CancellationToken,
    ) -> Result<Self, String> {
        Self::prepare(app, cancel, true, None).await
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    async fn prepare(
        app: &AppHandle,
        cancel: &CancellationToken,
        parallel: bool,
        request_id: Option<&str>,
    ) -> Result<Self, String> {
        if cancel.is_cancelled() {
            return Err("已取消，事件未投递".into());
        }
        let state = app.state::<AppState>();
        let generation = if parallel {
            None
        } else {
            Some(
                state
                    .generation_lock
                    .clone()
                    .try_lock_owned()
                    .map_err(|_| STAGE_BUSY.to_string())?,
            )
        };
        if !super::event_tools::gate_allows(app).await {
            return Err("固定剧本或编辑器试玩期间不能插播".to_string());
        }
        let playback = state
            .god_agent
            .as_ref()
            .ok_or("导演服务不可用")?
            .director
            .playback
            .clone();
        let uuid = uuid::Uuid::new_v4();
        let id = request_id.map_or_else(|| uuid.to_string(), |request_id| format!("{request_id}:{uuid}"));
        {
            let mut pending = playback.pending.lock().unwrap();
            if pending.is_some() {
                return Err("已有导演插播正在播放".to_string());
            }
            *pending = Some(Pending {
                id: id.clone(),
                reply: None,
            });
        }
        let lease = Self {
            app: app.clone(),
            id,
            playback,
            parallel,
            release_choices: false,
            _generation: generation,
        };
        let reply = lease.request("ready")?;
        lease.emit("prepare", false, None)?;
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err("已取消，事件未投递".to_string()),
            result = wait_receipt(reply, Duration::from_secs(5)) => result?,
        }
        Ok(lease)
    }

    fn request(&self, phase: &str) -> Result<oneshot::Receiver<Receipt>, String> {
        let (tx, rx) = oneshot::channel();
        let mut pending = self.playback.pending.lock().unwrap();
        let pending = pending
            .as_mut()
            .filter(|p| p.id == self.id)
            .ok_or("插播已经结束")?;
        pending.reply = Some((phase.into(), tx));
        Ok(rx)
    }

    fn emit(&self, phase: &str, cancelled: bool, step: Option<usize>) -> Result<(), String> {
        self.app
            .emit_to(
                "main",
                "director:stage",
                serde_json::json!({
                    "id": self.id, "phase": phase, "cancelled": cancelled,
                    "parallel": self.parallel, "step": step,
                }),
            )
            .map_err(|e| format!("发送插播信号失败：{e}"))
    }

    pub async fn finish(&self, cancel: &CancellationToken, step: usize) -> Result<(), String> {
        let reply = self.request(&format!("finished:{step}"))?;
        self.emit("finish", cancel.is_cancelled(), Some(step))?;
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
                self.emit("cancel", true, None)?;
                tokio::time::timeout(Duration::from_secs(5), &mut wait).await
                    .map_err(|_| "停止后未收到播放回执，请检查主窗口".to_string())?
            },
        }
    }
    pub async fn wait_for_choice(&self, cancel: &CancellationToken) -> Receipt {
        let reply = self.request("choice")?;
        self.emit("choice", false, None)?;
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Err("选项已取消".into()),
            result = reply => result.map_err(|_| "选项回执通道已关闭")?,
        }
    }

    pub fn complete(&mut self, choice_answered: bool) {
        self.release_choices = true;
        if choice_answered && let Some(core) = &self.app.state::<AppState>().god_agent {
            core.director.unit.send_if_modified(|unit| {
                let Some(unit) = unit.as_mut().filter(|unit| unit.at_boundary) else { return false; };
                unit.choice_answered = true;
                true
            });
        }
    }
}

impl Drop for StageLease {
    fn drop(&mut self) {
        let mut pending = self.playback.pending.lock().unwrap();
        if pending.as_ref().is_some_and(|p| p.id == self.id) {
            *pending = None;
            let _ = self.emit("release", !self.release_choices, None);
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
    async fn 迟到与错阶段回执不能结束当前插播() {
        let playback = Playback::default();
        let (tx, rx) = oneshot::channel();
        *playback.pending.lock().unwrap() = Some(Pending {
            id: "current".into(),
            reply: Some(("finished:2".into(), tx)),
        });
        assert!(playback.acknowledge("old", "finished", None).is_err());
        assert!(playback.acknowledge("current", "finished:1", None).is_err());
        playback
            .acknowledge("current", "finished:2", Some("素材加载失败".into()))
            .unwrap();
        assert_eq!(rx.await.unwrap(), Err("素材加载失败".into()));
        assert!(playback.acknowledge("current", "finished:2", None).is_err());
    }
}
