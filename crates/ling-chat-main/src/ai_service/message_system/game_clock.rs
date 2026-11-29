//! 游戏虚拟时钟：决定「时间感知」注入给 LLM 的当前时刻。
//!
//! 三种模式（按优先级）：
//! - 使用真实时间（默认）：直接取设备本地时间；
//! - 关闭真实时间 + 时间固定：永远返回用户设定的基准时刻；
//! - 关闭真实时间 + 不固定：从基准时刻起，随真实时间流逝。
//!
//! `GameClock` 内部用 `Arc<RwLock<..>>` 包裹，宿主（IPC 命令）与 `MessageProcessor`
//! 各持一份克隆，改一处即时对所有读取生效，无需重启。
//!
//! 另带一个「待提醒」开关：用户改完时间关闭设置窗口时置位，让下一条消息强制
//! 注入一次时间提醒。用 `AtomicBool` 保证多次置位不累加，消费一次即清零。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Local, TimeZone};

/// 时钟的可变状态快照。
#[derive(Debug, Clone)]
pub struct ClockState {
    /// 是否向 LLM 注入时间提醒（对应高级设置的「启用时间感知」）。
    pub time_sense_enabled: bool,
    /// 是否跟随设备真实时间；关闭后才允许自定义基准与固定。
    pub use_real_time: bool,
    /// 真实时间关闭时：时间是否钉死在基准值不流逝。
    pub fixed: bool,
    /// 自定义基准时刻（epoch 毫秒，按本地时区解释）。
    pub base_ms: i64,
    /// 基准生效那一刻的真实时间（epoch 毫秒），用于「不固定」模式下的流逝叠加。
    pub anchor_ms: i64,
}

impl Default for ClockState {
    fn default() -> Self {
        Self {
            time_sense_enabled: true,
            use_real_time: true,
            fixed: false,
            base_ms: Local::now().timestamp_millis(),
            anchor_ms: Local::now().timestamp_millis(),
        }
    }
}

/// 前端可下发的局部更新；`None` 字段保持原值。
#[derive(Debug, Clone, Default)]
pub struct ClockPatch {
    pub time_sense_enabled: Option<bool>,
    pub use_real_time: Option<bool>,
    pub fixed: Option<bool>,
    /// 新的基准时刻（epoch 毫秒）；下发时同步刷新流逝锚点为当前真实时间。
    pub base_ms: Option<i64>,
}

#[derive(Clone)]
pub struct GameClock {
    state: Arc<RwLock<ClockState>>,
    /// 下一条消息是否强制注入一次时间提醒。
    pending_reminder: Arc<AtomicBool>,
}

impl GameClock {
    pub fn new(initial: ClockState) -> Self {
        Self {
            state: Arc::new(RwLock::new(initial)),
            pending_reminder: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn state(&self) -> ClockState {
        self.state.read().unwrap().clone()
    }

    /// 应用前端下发的更新并返回新快照。
    pub fn update(&self, patch: ClockPatch) -> ClockState {
        let now_ms = Local::now().timestamp_millis();
        let mut guard = self.state.write().unwrap();
        if let Some(v) = patch.time_sense_enabled {
            guard.time_sense_enabled = v;
        }
        // 从真实时间切到自定义时，基准与锚点同时对齐到当前，避免时间突然跳变。
        if let Some(v) = patch.use_real_time {
            if guard.use_real_time && !v {
                guard.base_ms = now_ms;
                guard.anchor_ms = now_ms;
            }
            guard.use_real_time = v;
        }
        if let Some(v) = patch.fixed {
            guard.fixed = v;
        }
        // 改基准时刻时同步刷新流逝锚点，让「不固定」从新基准起走。
        if let Some(v) = patch.base_ms {
            guard.base_ms = v;
            guard.anchor_ms = now_ms;
        }
        guard.clone()
    }

    /// 标记下一条消息强制注入一次时间提醒（重复置位不累加）。
    pub fn force_next_reminder(&self) {
        self.pending_reminder.store(true, Ordering::Release);
    }

    /// 取出并清除「待提醒」标志。
    pub fn take_pending_reminder(&self) -> bool {
        self.pending_reminder.swap(false, Ordering::AcqRel)
    }

    /// 计算注入给 LLM 的时间字符串（`%Y/%m/%d %H:%M`）；时间感知关闭时返回 `None`。
    pub fn sense_string(&self) -> Option<String> {
        let s = self.state();
        if !s.time_sense_enabled {
            return None;
        }
        let ms = if s.use_real_time {
            Local::now().timestamp_millis()
        } else if s.fixed {
            s.base_ms
        } else {
            let elapsed = (Local::now().timestamp_millis() - s.anchor_ms).max(0);
            s.base_ms + elapsed
        };
        let dt: DateTime<Local> = Local.timestamp_millis_opt(ms).single()?;
        Some(dt.format("%Y/%m/%d %H:%M").to_string())
    }
}
