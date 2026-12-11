use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Schedule {
    #[default]
    Manual,
    Fixed { interval: u32, remaining: u32 },
    SelfScheduled { remaining: Option<u32> },
}

impl Schedule {
    pub fn configure(mode: &str, interval: Option<u32>) -> Result<Self, String> {
        match mode {
            "manual" => Ok(Self::Manual),
            "fixed" => {
                let interval = interval.filter(|n| *n > 0).ok_or("固定间隔必须是正整数")?;
                Ok(Self::Fixed { interval, remaining: interval })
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
            Self::Fixed { interval, remaining } if *interval > 0 => {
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

#[derive(Clone, Debug)]
pub struct ChatUnit {
    pub id: String,
    pub generation: u64,
    pub director_interaction: bool,
    pub generated: Option<bool>,
    pub at_boundary: bool,
    pub choice_answered: bool,
    pub cancelled: bool,
}

impl ChatUnit {
    pub fn claim_boundary(&mut self, id: &str) -> bool {
        if self.id != id || self.generated.is_none() || self.cancelled || self.at_boundary {
            return false;
        }
        self.at_boundary = true;
        true
    }

    pub fn counts_for_schedule(&self) -> bool {
        self.generated == Some(true) && !self.director_interaction
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 仅匹配且未取消的完成单元能领取一次边界() {
        let mut unit = ChatUnit {
            id: "当前档".into(),
            generation: 2,
            director_interaction: false,
            generated: None,
            at_boundary: false,
            choice_answered: false,
            cancelled: false,
        };
        assert!(!unit.claim_boundary("当前档"));
        unit.generated = Some(true);
        assert!(!unit.claim_boundary("旧档"));
        unit.cancelled = true;
        assert!(!unit.claim_boundary("当前档"));
        unit.cancelled = false;
        assert!(unit.claim_boundary("当前档"));
        assert!(!unit.claim_boundary("当前档"));
        assert!(unit.counts_for_schedule());
        unit.director_interaction = true;
        assert!(!unit.counts_for_schedule());
        unit.director_interaction = false;
        unit.generated = Some(false);
        assert!(!unit.counts_for_schedule());
    }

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
