use super::cancel::SyncCancel;
use super::classify::Stage;
use super::halt::Halt;
use super::sink::FolderCursor;
use super::{MAX_SEARCHES_PER_WINDOW, SEARCH_CHUNK};
use crate::error::ImapError;
use crate::session::{FolderState, ReadOnlySession, UidRange};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct UidWindow {
    pub(super) low: u32,
    pub(super) size: usize,
}

impl UidWindow {
    fn search_limit(self) -> usize {
        self.size.saturating_add(1)
    }
}

pub(super) struct UidPlan {
    pub(super) uids: Vec<u32>,
    pub(super) next_low: Option<u32>,
    pub(super) final_mark: u32,
}

pub(super) async fn plan_uids(
    session: &mut ReadOnlySession,
    cancel: &SyncCancel,
    state: &FolderState,
    window: UidWindow,
) -> Result<UidPlan, Halt> {
    let found = match state.uid_next {
        Some(uid_next) => {
            search_chunks(session, cancel, window, uid_next.saturating_sub(1)).await?
        }
        None => search_open(session, cancel, window).await?,
    };
    Ok(fit_window(found, state, window))
}

fn fit_window(mut uids: Vec<u32>, state: &FolderState, window: UidWindow) -> UidPlan {
    let overflows = uids.len() > window.size;
    uids.truncate(window.size);
    UidPlan {
        next_low: overflows.then(|| mark_after(window.low, &uids)),
        final_mark: final_mark(window.low, state, &uids),
        uids,
    }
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

pub(super) fn resume_point(stored: &FolderCursor, state: &FolderState) -> u32 {
    if stored.uid_validity == state.uid_validity {
        stored.uid_next.max(1)
    } else {
        1
    }
}

fn chunk_width(low: u32, high: u32) -> u32 {
    let span = high.saturating_sub(low).saturating_add(1);
    span.div_ceil(MAX_SEARCHES_PER_WINDOW).max(SEARCH_CHUNK)
}

fn chunk_bounds(low: u32, high: u32) -> impl Iterator<Item = (u32, u32)> {
    let width = chunk_width(low, high);
    (low..=high)
        .step_by(width as usize)
        .map(move |first| (first, first.saturating_add(width - 1).min(high)))
}

async fn search_chunks(
    session: &mut ReadOnlySession,
    cancel: &SyncCancel,
    window: UidWindow,
    high: u32,
) -> Result<Vec<u32>, Halt> {
    let mut uids = Vec::new();
    for (first, last) in chunk_bounds(window.low, high) {
        let range = UidRange::between(first, last).map_err(folder_halt)?;
        let wanted = window.search_limit() - uids.len();
        uids.extend(
            cancel
                .guard_imap(Stage::Folder, session.search_lowest_uids(range, wanted))
                .await?,
        );
        if uids.len() > window.size {
            break;
        }
    }
    Ok(uids)
}

async fn search_open(
    session: &mut ReadOnlySession,
    cancel: &SyncCancel,
    window: UidWindow,
) -> Result<Vec<u32>, Halt> {
    let range = UidRange::starting_at(window.low).map_err(folder_halt)?;
    cancel
        .guard_imap(
            Stage::Folder,
            session.search_lowest_uids(range, window.search_limit()),
        )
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

    #[test]
    fn wide_spans_widen_the_chunks_to_the_search_budget() {
        let bounds: Vec<(u32, u32)> = chunk_bounds(1, u32::MAX - 1).collect();

        assert_eq!(bounds.len(), MAX_SEARCHES_PER_WINDOW as usize);
        assert_eq!(bounds.first(), Some(&(1, 21_474_837)));
        assert_eq!(bounds.last().map(|bound| bound.1), Some(u32::MAX - 1));
        assert_eq!(chunk_width(1, 1_000_000), SEARCH_CHUNK);
    }

    #[test]
    fn full_window_keeps_its_size_and_resumes_after_its_last_uid() {
        let window = UidWindow { low: 4, size: 2 };
        let filled = FolderState {
            exists: 3,
            ..state(7)
        };

        let overflowing = fit_window(vec![5, 8, 9], &filled, window);
        let fitting = fit_window(vec![5, 8], &filled, window);

        assert_eq!(overflowing.uids, [5, 8]);
        assert_eq!(overflowing.next_low, Some(9));
        assert_eq!(fitting.uids, [5, 8]);
        assert_eq!(fitting.next_low, None);
        assert_eq!(fitting.final_mark, 9);
    }
}
