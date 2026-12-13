//! 导演唤醒模式与自然聊天单元的完成判定。
//! 计数只随已生成且播放完的玩家输入推进。

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Schedule {
    #[default]
    Manual,
    Fixed {
        interval: u32,
        remaining: u32,
    },
    SelfScheduled {
        remaining: Option<u32>,
    },
}

impl Schedule {
    pub fn configure(mode: &str, interval: Option<u32>) -> Result<Self, String> {
        match mode {
            "manual" => Ok(Self::Manual),
            "fixed" => {
                let interval = interval.filter(|n| *n > 0).ok_or("固定间隔必须是正整数")?;
                Ok(Self::Fixed {
                    interval,
                    remaining: interval,
                })
            },
            "self_scheduled" => Ok(Self::SelfScheduled { remaining: None }),
            _ => Err("未知的导演模式".into()),
        }
    }

    pub fn set_next(&mut self, units: Option<u32>) -> Result<(), &'static str> {
        let Self::SelfScheduled { remaining } = self else {
            return Err("只有自主模式可安排下次唤醒");
        };
        if units == Some(0) {
            return Err("下次间隔必须是正整数");
        }
        *remaining = units;
        Ok(())
    }

    pub fn complete_unit(&mut self) -> bool {
        match self {
            Self::Fixed {
                interval,
                remaining,
            } if *interval > 0 => {
                *remaining = remaining.saturating_sub(1);
                if *remaining == 0 {
                    *remaining = *interval;
                    return true;
                }
            },
            Self::SelfScheduled { remaining: Some(1) } => {
                *self = Self::SelfScheduled { remaining: None };
                return true;
            },
            Self::SelfScheduled { remaining: Some(n) } if *n > 1 => *n -= 1,
            _ => {},
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 固定间隔到期后恢复用户间隔() {
        assert!(Schedule::configure("fixed", Some(0)).is_err());
        let mut schedule = Schedule::configure("fixed", Some(2)).unwrap();
        assert!(schedule.set_next(Some(1)).is_err());
        assert!(!schedule.complete_unit());
        assert!(schedule.complete_unit());
        assert!(!schedule.complete_unit());
    }

    #[test]
    fn 自主唤醒仅消费一次且可以取消() {
        let mut schedule = Schedule::configure("self_scheduled", None).unwrap();
        assert!(!schedule.complete_unit());
        assert!(schedule.set_next(Some(0)).is_err());
        schedule.set_next(Some(1)).unwrap();
        assert!(schedule.complete_unit());
        assert!(!schedule.complete_unit());
        schedule.set_next(Some(1)).unwrap();
        schedule.set_next(None).unwrap();
        assert!(!schedule.complete_unit());
    }
}
