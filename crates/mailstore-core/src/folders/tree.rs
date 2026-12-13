use std::collections::HashMap;

use mailstore_store::{AccountId, FolderEntry, FolderId};

use super::FolderSummary;

pub(super) fn with_parents(entries: Vec<FolderEntry>) -> Vec<FolderSummary> {
    let ids_by_path: HashMap<String, FolderId> = entries
        .iter()
        .map(|entry| (entry.path.clone(), entry.id))
        .collect();
    entries
        .into_iter()
        .map(|entry| {
            let parent = parent_of(&entry, &ids_by_path);
            summarize(entry, parent)
        })
        .collect()
}

fn parent_of(entry: &FolderEntry, ids_by_path: &HashMap<String, FolderId>) -> Option<FolderId> {
    if entry.delimiter.is_empty() {
        return None;
    }
    let (parent_path, _leaf) = entry.path.rsplit_once(entry.delimiter.as_str())?;
    ids_by_path.get(parent_path).copied()
}

fn summarize(entry: FolderEntry, parent: Option<FolderId>) -> FolderSummary {
    let account: AccountId = entry.account;
    FolderSummary {
        id: entry.id,
        account,
        path: entry.path,
        delimiter: entry.delimiter,
        display_name: entry.display_name,
        parent,
    }
}
