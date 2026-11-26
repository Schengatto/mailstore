use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedCommand {
    pub verb: String,
    pub arguments: String,
    pub encrypted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CommandLog {
    entries: Arc<Mutex<Vec<RecordedCommand>>>,
}

impl CommandLog {
    pub fn snapshot(&self) -> Vec<RecordedCommand> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn record(&self, command: RecordedCommand) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(command);
    }
}
