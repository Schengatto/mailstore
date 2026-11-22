use std::time::Duration;

const DEFAULT_IDLE_SECONDS: u64 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleTimeout {
    Never,
    After(Duration),
}

impl Default for IdleTimeout {
    fn default() -> Self {
        Self::After(Duration::from_secs(DEFAULT_IDLE_SECONDS))
    }
}

impl IdleTimeout {
    pub fn has_expired(self, idle_for: Duration) -> bool {
        match self {
            Self::Never => false,
            Self::After(limit) => idle_for >= limit,
        }
    }
}
