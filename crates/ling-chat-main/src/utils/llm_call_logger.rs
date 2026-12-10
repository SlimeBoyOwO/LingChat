//! LLM 调用日志模块
//!
//! 两种输出：
//! - 文件日志：一次调用一个 JSON 写入 `data/log/llm/`，文件名格式
//!   `{YYYYMMDD_HHMMSS}_{provider}_{序列号:05}.json`，内含 `request` 与
//!   `response` 两段（流式与非流式都记，回复在流末尾合并落盘），
//!   由 `log.llm_call_log` 设置控制开关，默认关闭，保存后即时生效；
//!   写盘交给 spawn_blocking，不阻塞发出请求的异步线程；
//!   超过一天的旧文件在启动时和写入时定期删除，不会无限堆积。
//! - 内存快照：保留最近若干条请求的可读摘要，恒开、不落盘，
//!   供调试指令 `/查看原始记忆` 查看「拼装完成后实际下发的上下文」。
//!   一轮回复之后还会跟着好感度评估、发言人判定、记忆压缩等后台请求，
//!   只留最后一条必然被它们挤掉，所以按环形缓冲留多条。

use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use chrono::Local;

/// 全局开关（由设置控制，默认关闭；保存设置时热更新）
static ENABLED: AtomicBool = AtomicBool::new(false);

/// LLM 请求日志输出目录
static LOG_DIR: OnceLock<std::path::PathBuf> = OnceLock::new();

/// 请求计数器，用于文件名中的序列号
static REQUEST_COUNTER: AtomicU32 = AtomicU32::new(0);

/// 上次清理过期文件的时刻（unix 秒），用于给写入路径上的清理做节流
static LAST_CLEANUP_SECS: AtomicI64 = AtomicI64::new(0);

/// 最近若干条下发请求的摘要（可读文本，旧 → 新）。
static RECENT_REQUESTS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// 主对话最近一次请求的上下文规模与工具集。
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequestSnapshot {
    pub round: usize,
    pub at: String,
    pub provider: String,
    pub model: String,
    pub message_count: usize,
    pub system_chars: usize,
    pub tools: Vec<String>,
    /// 相对上一次请求新增与移除的工具。工具在请求体最前面，集合一变缓存前缀即失效。
    pub added_tools: Vec<String>,
    pub removed_tools: Vec<String>,
    pub tool_set_changed: bool,
}

/// 主对话最近一次请求的用量（流结束时写入）。
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatUsageSnapshot {
    pub at: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    pub cached_tokens: u64,
}

static CHAT_REQUEST: Mutex<Option<ChatRequestSnapshot>> = Mutex::new(None);
static CHAT_USAGE: Mutex<Option<ChatUsageSnapshot>> = Mutex::new(None);

/// 环形缓冲容量。一轮回复会连着发出主对话、发言人判定、好感度评估、记忆压缩等多条请求，
/// 留够一轮有余的深度，才回溯得到想看的那条主对话。
const MAX_RECENT_REQUESTS: usize = 12;

/// 请求体文件保留时长：超过一天的删除
const MAX_FILE_AGE_SECS: i64 = 24 * 60 * 60;

/// 两次清理的最小间隔。清理要遍历目录，不能每次写文件都做。
const CLEANUP_INTERVAL_SECS: i64 = 60 * 60;

/// 初始化 LLM 请求日志模块
///
/// 在 `data_dir/log/llm/` 下创建日志目录。
/// `enable` 为 `false` 时仍会创建目录结构，但不写入日志。
pub fn init(data_dir: &Path, enable: bool) {
    let log_dir = data_dir.join("log").join("llm");
    let _ = fs::create_dir_all(&log_dir);
    LOG_DIR.set(log_dir).ok();
    ENABLED.store(enable, Ordering::Release);
    if enable {
        tracing::info!("LLM 调用日志已启用，输出目录: data/log/llm/");
    }
    cleanup_expired_files();
}

/// 热更新文件日志开关（`log.llm_call_log` 保存时调用，无需重启）
pub fn set_enabled(enable: bool) {
    ENABLED.store(enable, Ordering::Release);
    tracing::info!("LLM 调用日志已{}", if enable { "开启" } else { "关闭" });
}

/// 将模型名等片段清洗成合法的文件名片段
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

/// 一次 LLM 调用的文件日志记录器。
///
/// 由 [`begin_call`] 创建（开关关闭时返回 `None`，调用方据此跳过序列化与聚合），
/// 回复到位后调用 [`CallLog::finish`]，请求段和回复段合并成一个 JSON 落盘。
pub struct CallLog {
    path: std::path::PathBuf,
    provider: String,
    model: String,
    stream: bool,
    started_at: String,
}

/// 开始记录一次调用，同时确定文件名（时间戳取发起时刻）。
pub fn begin_call(provider: &str, model: &str, stream: bool) -> Option<CallLog> {
    if !ENABLED.load(Ordering::Acquire) {
        return None;
    }
    let log_dir = LOG_DIR.get()?.clone();
    let counter = REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let now = Local::now();
    let path = log_dir.join(format!(
        "{}_{}_{:05}.json",
        now.format("%Y%m%d_%H%M%S"),
        sanitize_for_filename(provider),
        counter
    ));
    Some(CallLog {
        path,
        provider: provider.to_string(),
        model: model.to_string(),
        stream,
        started_at: now.format("%Y-%m-%d %H:%M:%S").to_string(),
    })
}

impl CallLog {
    /// 合并请求与回复并落盘。
    pub fn finish(&self, request: serde_json::Value, response: serde_json::Value) {
        let record = serde_json::json!({
            "provider": self.provider,
            "model": self.model,
            "stream": self.stream,
            "started_at": self.started_at,
            "finished_at": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            "request": request,
            "response": response,
        });
        write_record(self.path.clone(), record);
    }
}

/// 落盘。序列化与写文件交给 blocking 线程，不占用发出请求的异步线程。
///
/// 当前线程没有 tokio 运行时上下文时（流在运行时之外被释放会走到这里）就地同步写：
/// 本模块的写入点之一是 `StreamRecorder::drop`，在这种上下文里 `spawn_blocking` 会 panic，
/// 而 panic 若落在 Drop 期间就是直接 abort。日志不值得换来一次崩溃。
fn write_record(path: std::path::PathBuf, record: serde_json::Value) {
    let write = move || {
        let formatted = serde_json::to_string_pretty(&record).unwrap_or_default();
        if let Err(e) = fs::write(&path, &formatted) {
            tracing::warn!("写入 LLM 调用日志失败: {e}");
        }
        cleanup_expired_files();
    };

    match tokio::runtime::Handle::try_current() {
        Ok(handle) => {
            let _ = handle.spawn_blocking(write);
        },
        Err(_) => write(),
    }
}

/// 删除超过 `MAX_FILE_AGE_SECS` 的请求体文件。
///
/// 在启动时（`init`）和每次写入后调用；距上次清理不足 `CLEANUP_INTERVAL_SECS`
/// 时直接返回，省掉遍历目录的开销。
fn cleanup_expired_files() {
    let Some(log_dir) = LOG_DIR.get() else { return };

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

    let cutoff = now - MAX_FILE_AGE_SECS;
    let Ok(entries) = fs::read_dir(log_dir) else {
        return;
    };
    let mut deleted = 0u32;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(metadata) = path.metadata()
            && let Ok(modified) = metadata.modified()
        {
            let modified: chrono::DateTime<Local> = modified.into();
            if modified.timestamp() < cutoff && fs::remove_file(&path).is_ok() {
                deleted += 1;
            }
        }
    }
    if deleted > 0 {
        tracing::info!("已清理 {deleted} 个过期 LLM 调用日志（超过一天）");
    }
}

/// 压入一条请求摘要。摘要由 provider 侧渲染（只有那边拿得到结构化类型）。
pub fn push_request_summary(rendered: String) {
    let mut queue = RECENT_REQUESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if queue.len() >= MAX_RECENT_REQUESTS {
        queue.pop_front();
    }
    queue.push_back(rendered);
}

/// 记录主对话的一轮真实请求。用量属于上一轮，先清空，等本轮流结束再写。
pub fn record_chat_request(
    round: usize,
    provider: &str,
    model: &str,
    message_count: usize,
    system_chars: usize,
    tools: Vec<String>,
) {
    let mut guard = CHAT_REQUEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (added_tools, removed_tools) = match guard.as_ref() {
        Some(previous) => (
            tools
                .iter()
                .filter(|name| !previous.tools.contains(name))
                .cloned()
                .collect(),
            previous
                .tools
                .iter()
                .filter(|name| !tools.contains(name))
                .cloned()
                .collect(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    let tool_set_changed = !added_tools.is_empty() || !removed_tools.is_empty();
    *guard = Some(ChatRequestSnapshot {
        round,
        at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        provider: provider.to_string(),
        model: model.to_string(),
        message_count,
        system_chars,
        tools,
        added_tools,
        removed_tools,
        tool_set_changed,
    });
    drop(guard);
    if let Ok(mut usage) = CHAT_USAGE.lock() {
        *usage = None;
    }
}

/// 记录主对话本轮请求的用量。
pub fn record_chat_usage(
    prompt_tokens: u64,
    completion_tokens: u64,
    total_tokens: u64,
    cached_tokens: u64,
) {
    if let Ok(mut guard) = CHAT_USAGE.lock() {
        *guard = Some(ChatUsageSnapshot {
            at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            prompt_tokens,
            completion_tokens,
            total_tokens,
            cached_tokens,
        });
    }
}

/// 主对话最近一次请求与用量（供上下文状态面板读取）。
pub fn chat_status() -> (Option<ChatRequestSnapshot>, Option<ChatUsageSnapshot>) {
    let request = CHAT_REQUEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let usage = CHAT_USAGE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    (request, usage)
}

/// 取最近若干条请求摘要，最新的在前（看日志时最关心的那条离顶部最近）。
pub fn recent_request_summaries() -> Vec<String> {
    RECENT_REQUESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .rev()
        .cloned()
        .collect()
}
