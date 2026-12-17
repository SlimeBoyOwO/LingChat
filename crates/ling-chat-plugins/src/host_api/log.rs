//! 插件会话日志：一次脚本执行对应一个文件，`plugin_host.log` 与 wasm 组件的
//! 标准输出/标准错误都写进同一份，方便把「脚本说了什么」和「组件算了什么」对上。
//!
//! 落盘位置是 `data/log/plugin/{plugin_id}_{uuidv7}.log`。这个目录不在
//! `utils::file_logger::cleanup_old_logs` 的管辖内（它只清 `log/app`），所以过期
//! 清理由这里自己做，节流方式同 `utils::llm_call_logger`。

use std::cell::RefCell;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::Local;
use rustpython_vm::{PyObjectRef, VirtualMachine};
use uuid::Uuid;

use super::value_to_pyobject;

/// 两次清理的最小间隔。清理要遍历目录，不能每次写日志都做。
const CLEANUP_INTERVAL_SECS: i64 = 60 * 60;

/// 读不到设置时的保留天数，与 `app/logging.rs` 里的默认值一致。
const DEFAULT_RETENTION_DAYS: i64 = 10;

static LAST_CLEANUP_SECS: AtomicI64 = AtomicI64::new(0);

/// 把插件 id 清洗成合法的文件名片段。
fn sanitize_for_filename(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    if cleaned.is_empty() {
        "-".to_string()
    } else {
        cleaned
    }
}

/// 日志保留天数来自设置，读不到用默认值。
fn retention_days() -> i64 {
    crate::app_handle()
        .and_then(|app| ling_chat_main::config::settings_store(&app).ok())
        .and_then(|store| store.get(ling_chat_main::config::keys::LOG_RETENTION_DAYS))
        .and_then(|v| v.as_u64())
        .map(|n| n as i64)
        .unwrap_or(DEFAULT_RETENTION_DAYS)
}

/// 删除 `log/plugin/` 下超过保留天数的 `.log`，距上次清理不足一小时时直接返回。
fn cleanup_old_session_logs(log_dir: &std::path::Path) {
    if !log_dir.is_dir() {
        return;
    }
    let now = Local::now().timestamp();
    let last = LAST_CLEANUP_SECS.load(Ordering::Relaxed);
    if last != 0 && now - last < CLEANUP_INTERVAL_SECS {
        return;
    }
    if LAST_CLEANUP_SECS
        .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }

    let days = retention_days().max(1);
    let cutoff = Local::now() - chrono::Duration::days(days);
    let Ok(entries) = fs::read_dir(log_dir) else {
        return;
    };
    let mut deleted = 0u32;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("log") {
            continue;
        }
        if let Ok(metadata) = path.metadata()
            && let Ok(modified) = metadata.modified()
        {
            let modified: chrono::DateTime<Local> = modified.into();
            if modified < cutoff && fs::remove_file(&path).is_ok() {
                deleted += 1;
            }
        }
    }
    if deleted > 0 {
        tracing::info!("已清理 {deleted} 个过期插件日志（超过 {days} 天）");
    }
}

/// 一次脚本执行的日志文件。文件句柄缺失（开关关闭或打开失败）时写入静默成功。
pub(crate) struct SessionLog {
    file: Option<std::sync::Mutex<std::fs::File>>,
}

impl SessionLog {
    /// 按插件 id 开一个本次执行专用的日志文件。
    pub(crate) fn open(plugin_id: &str) -> Arc<Self> {
        let dir = ling_chat_main::api::data_dir().join("log").join("plugin");
        Self::open_in(&dir, plugin_id)
    }

    /// 在指定目录开一个本次执行专用的日志文件（`open` 与测试共用）。
    pub(crate) fn open_in(dir: &std::path::Path, plugin_id: &str) -> Arc<Self> {
        cleanup_old_session_logs(dir);
        if !ling_chat_main::utils::file_logger::LOG_ENABLED.load(Ordering::Acquire) {
            return Arc::new(Self { file: None });
        }
        let _ = fs::create_dir_all(dir);
        let name = format!(
            "{}_{}.log",
            sanitize_for_filename(plugin_id),
            Uuid::now_v7()
        );
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(name))
            .ok();
        Arc::new(Self {
            file: file.map(std::sync::Mutex::new),
        })
    }

    /// 写一行 `{时间} [{级别}] {消息}`。每次写完立刻 flush：release 是 panic=abort，
    /// 不能指望 Drop 把缓冲带出去。
    pub(crate) fn write_line(&self, level: &str, message: &str) {
        let Some(file) = &self.file else { return };
        let Ok(mut file) = file.lock() else { return };
        let time = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let _ = writeln!(file, "{time} [{level}] {message}");
        let _ = file.flush();
    }

    /// 写原样字节（wasm 的标准输出流走这里，不补级别前缀）。
    pub(crate) fn write_raw(&self, bytes: &[u8]) {
        let Some(file) = &self.file else { return };
        let Ok(mut file) = file.lock() else { return };
        let _ = file.write_all(bytes);
        let _ = file.flush();
    }
}

thread_local! {
    /// 当前线程正在执行的插件的会话日志。
    static SESSION_LOG: RefCell<Option<Arc<SessionLog>>> = const { RefCell::new(None) };
}

pub(crate) struct SessionLogGuard {
    prev: Option<Arc<SessionLog>>,
}

impl Drop for SessionLogGuard {
    fn drop(&mut self) {
        SESSION_LOG.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                *slot = std::mem::take(&mut self.prev);
            }
        });
    }
}

/// 为本次脚本执行挂上会话日志，guard Drop 时还原（嵌套执行不串味）。
pub(crate) fn set_session_log(plugin_id: &str) -> SessionLogGuard {
    let log = SessionLog::open(plugin_id);
    let prev = SESSION_LOG.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return None;
        };
        std::mem::replace(&mut *slot, Some(log))
    });
    SessionLogGuard { prev }
}

pub(crate) fn current_session_log() -> Option<Arc<SessionLog>> {
    SESSION_LOG.with(|cell| cell.try_borrow().ok().and_then(|slot| slot.clone()))
}

pub(super) fn log(level: String, message: String, vm: &VirtualMachine) -> PyObjectRef {
    match current_session_log() {
        Some(log) => {
            log.write_line(&level, &message);
            value_to_pyobject(vm, &serde_json::json!({ "ok": true }))
        },
        None => value_to_pyobject(
            vm,
            &serde_json::json!({ "ok": false, "error": "会话日志不可用" }),
        ),
    }
}
