use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const MAX_EPOCH_MS: u64 = 253_402_300_799_999;

pub trait WallClock {
    fn now(&self) -> SystemTime;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemWallClock;

impl WallClock for SystemWallClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

pub(crate) fn to_epoch_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
    })
}

pub(crate) fn from_epoch_ms(epoch_ms: u64) -> Option<SystemTime> {
    if epoch_ms > MAX_EPOCH_MS {
        return None;
    }
    UNIX_EPOCH.checked_add(Duration::from_millis(epoch_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_ms_round_trips() {
        let epoch_ms = 1_795_000_030_123;
        assert_eq!(to_epoch_ms(from_epoch_ms(epoch_ms).unwrap()), epoch_ms);
    }

    #[test]
    fn times_before_the_epoch_saturate_at_zero() {
        let before_epoch = UNIX_EPOCH - Duration::from_secs(5);
        assert_eq!(to_epoch_ms(before_epoch), 0);
    }

    #[test]
    fn unrepresentable_epoch_ms_is_none() {
        assert!(from_epoch_ms(MAX_EPOCH_MS).is_some());
        assert_eq!(from_epoch_ms(MAX_EPOCH_MS + 1), None);
        assert_eq!(from_epoch_ms(u64::MAX), None);
    }

    #[test]
    fn system_clock_is_after_the_epoch() {
        assert!(to_epoch_ms(SystemWallClock.now()) > 0);
    }
}
