use super::SEARCH_CHUNK;
use super::cancel::SyncCancel;
use super::classify::Stage;
use super::halt::Halt;
use super::sink::FolderCursor;
use crate::error::ImapError;
use crate::session::{FolderState, ReadOnlySession, UidRange};

pub(super) struct UidPlan {
    pub(super) low: u32,
    pub(super) uids: Vec<u32>,
    pub(super) final_mark: u32,
}

pub(super) async fn plan_uids(
    session: &mut ReadOnlySession,
    cancel: &SyncCancel,
    stored: &FolderCursor,
    state: &FolderState,
) -> Result<UidPlan, Halt> {
    let low = resume_point(stored, state);
    let uids = match state.uid_next {
        Some(uid_next) => search_chunks(session, cancel, low, uid_next.saturating_sub(1)).await?,
        None => search_open(session, cancel, low).await?,
    };
    Ok(UidPlan {
        low,
        final_mark: final_mark(low, state, &uids),
        uids,
    })
}

fn final_mark(low: u32, state: &FolderState, uids: &[u32]) -> u32 {
    match state.uid_next {
        Some(uid_next) if state.exists == 0 => uid_next.max(low),
        _ => mark_after(low, uids),
    }
}

fn mark_after(low: u32, uids: &[u32]) -> u32 {
    uids.last()
        .map_or(low, |last| last.saturating_add(1))
        .max(low)
}

fn resume_point(stored: &FolderCursor, state: &FolderState) -> u32 {
    if stored.uid_validity == state.uid_validity {
        stored.uid_next.max(1)
    } else {
        1
    }
}

fn chunk_bounds(low: u32, high: u32) -> impl Iterator<Item = (u32, u32)> {
    (low..=high)
        .step_by(SEARCH_CHUNK as usize)
        .map(move |first| (first, first.saturating_add(SEARCH_CHUNK - 1).min(high)))
}

async fn search_chunks(
    session: &mut ReadOnlySession,
    cancel: &SyncCancel,
    low: u32,
    high: u32,
) -> Result<Vec<u32>, Halt> {
    let mut uids = Vec::new();
    for (first, last) in chunk_bounds(low, high) {
        let range = UidRange::between(first, last).map_err(folder_halt)?;
        uids.extend(
            cancel
                .guard_imap(Stage::Folder, session.search_uids(range))
                .await?,
        );
    }
    Ok(uids)
}

async fn search_open(
    session: &mut ReadOnlySession,
    cancel: &SyncCancel,
    low: u32,
) -> Result<Vec<u32>, Halt> {
    let range = UidRange::starting_at(low).map_err(folder_halt)?;
    cancel
        .guard_imap(Stage::Folder, session.search_uids(range))
        .await
}

fn folder_halt(error: ImapError) -> Halt {
    Halt::imap(&error, Stage::Folder)
}

#[cfg(test)]
mod tests {
    use super::super::sink::FolderKey;
    use super::*;

    fn cursor(uid_validity: u32, uid_next: u32) -> FolderCursor {
        FolderCursor {
            folder: FolderKey(1),
            uid_validity,
            uid_next,
        }
    }

    fn state(uid_validity: u32) -> FolderState {
        FolderState {
            uid_validity,
            uid_next: None,
            exists: 0,
        }
    }

    #[test]
    fn resume_point_follows_the_stored_mark_only_for_the_same_validity() {
        assert_eq!(resume_point(&cursor(7, 51), &state(7)), 51);
        assert_eq!(resume_point(&cursor(7, 51), &state(8)), 1);
        assert_eq!(resume_point(&cursor(0, 0), &state(0)), 1);
    }

    #[test]
    fn mark_after_follows_the_last_found_uid_never_uidnext() {
        assert_eq!(mark_after(5, &[]), 5);
        assert_eq!(mark_after(1, &[3, 9]), 10);
        assert_eq!(mark_after(1, &[u32::MAX]), u32::MAX);
    }

    #[test]
    fn empty_folder_is_marked_at_uidnext_and_others_after_the_last_found_uid() {
        let empty = FolderState {
            uid_next: Some(900),
            ..state(7)
        };
        let filled = FolderState { exists: 2, ..empty };

        assert_eq!(final_mark(5, &empty, &[]), 900);
        assert_eq!(final_mark(950, &empty, &[]), 950);
        assert_eq!(final_mark(5, &filled, &[]), 5);
        assert_eq!(final_mark(5, &filled, &[6, 8]), 9);
        assert_eq!(final_mark(5, &state(7), &[]), 5);
    }

    #[test]
    fn chunk_bounds_split_the_span_into_search_chunks() {
        let bounds: Vec<(u32, u32)> = chunk_bounds(1, 12000).collect();

        assert_eq!(bounds, [(1, 5000), (5001, 10000), (10001, 12000)]);
    }

    #[test]
    fn chunk_bounds_are_empty_when_nothing_is_new() {
        assert_eq!(chunk_bounds(4, 3).count(), 0);
        assert_eq!(chunk_bounds(1, 0).count(), 0);
        assert_eq!(chunk_bounds(u32::MAX, u32::MAX).count(), 1);
    }
}
