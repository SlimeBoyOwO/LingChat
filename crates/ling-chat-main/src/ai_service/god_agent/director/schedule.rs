//! 导演唤醒模式与自然聊天单元的完成判定。
//! 计数只随已生成且播放完的玩家输入推进。

use serde::{Deserialize, Serialize};

pub(super) const MAX_SELF_INTERVAL: u32 = 5;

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
        #[serde(deserialize_with = "read_interval")]
        remaining: u32,
    },
}

// 旧档未排期时下一轮唤醒，超长的自主倒计时按上限恢复。
fn read_interval<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(Option::<u32>::deserialize(d)?
        .unwrap_or(1)
        .clamp(1, MAX_SELF_INTERVAL))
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
            "self_scheduled" => Ok(Self::SelfScheduled { remaining: 1 }),
            _ => Err("未知的导演模式".into()),
        }
    }

    pub fn set_next(&mut self, units: u32) -> Result<(), &'static str> {
        let Self::SelfScheduled { remaining } = self else {
            return Err("只有自主模式可安排下次唤醒");
        };
        if !(1..=MAX_SELF_INTERVAL).contains(&units) {
            return Err("自主唤醒间隔必须是 1～5 的整数");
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
            // 到期后若未成功改期，下一轮仍可唤醒。
            Self::SelfScheduled { remaining } if *remaining <= 1 => return true,
            Self::SelfScheduled { remaining } => *remaining -= 1,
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
        assert!(schedule.set_next(1).is_err());
        assert!(!schedule.complete_unit());
        assert!(schedule.complete_unit());
        assert!(!schedule.complete_unit());
    }

    #[test]
    fn 自主首次唤醒与失败重试都在下一轮() {
        let mut schedule = Schedule::configure("self_scheduled", None).unwrap();
        assert!(schedule.complete_unit());
        assert!(schedule.complete_unit());
        schedule.set_next(2).unwrap();
        assert!(schedule.set_next(0).is_err());
        assert!(schedule.set_next(6).is_err());
        assert!(!schedule.complete_unit());
        assert!(schedule.complete_unit());
    }
}
