use std::time::{Instant, SystemTime};

pub trait Clock {
    fn now(&self) -> Instant;

    fn wall(&self) -> SystemTime {
        SystemTime::now()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
