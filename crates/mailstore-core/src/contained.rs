use tokio::task::spawn_blocking;

use crate::error::CoreError;

pub async fn contained<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, CoreError> {
    spawn_blocking(work)
        .await
        .map_err(|_| CoreError::MessageUnparsable)
}
