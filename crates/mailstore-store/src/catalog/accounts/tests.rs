use crate::catalog::writes::tests::{
    count_rows, message_ref, new_catalog, place, record, sample_account, text_with_body,
};
use crate::catalog::{AccountChanges, AccountId, AccountRecord, FolderMark};

const SECRET: &str = "fixture-pw";

pub(super) fn changes_for(username: &str) -> AccountChanges<'_> {
    AccountChanges {
        display_name: "Renamed",
        host: "mail.example.test",
        port: 143,
        use_tls: false,
        username,
    }
}

pub(super) fn stored_password(catalog: &crate::catalog::Catalog<'_>) -> String {
    catalog
        .connection()
        .query_row("SELECT password FROM credentials", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn created_account_reads_back_without_the_password() {
    let (_root, catalog) = new_catalog();
    let id = catalog
        .create_account(&sample_account("user@example.test"), SECRET)
        .unwrap();

    let record = catalog.account(id).unwrap().unwrap();

    assert_eq!(
        record,
        AccountRecord {
            id,
            provider_id: "generic".to_owned(),
            display_name: "Work".to_owned(),
            kind: "imap".to_owned(),
            host: "imap.example.test".to_owned(),
            port: 993,
            use_tls: true,
            username: "user@example.test".to_owned(),
            last_sync_at: None,
        }
    );
    assert!(!format!("{record:?}").contains(SECRET));
    assert_eq!(stored_password(&catalog), SECRET);
}

#[test]
fn unknown_account_reads_as_none() {
    let (_root, catalog) = new_catalog();
    assert_eq!(catalog.account(AccountId::new(42)).unwrap(), None);
}

#[test]
fn accounts_are_listed_by_id() {
    let (_root, catalog) = new_catalog();
    let first = catalog
        .create_account(&sample_account("a@example.test"), "x")
        .unwrap();
    let second = catalog
        .create_account(&sample_account("b@example.test"), "y")
        .unwrap();

    let ids: Vec<AccountId> = catalog
        .accounts()
        .unwrap()
        .iter()
        .map(|record| record.id)
        .collect();

    assert_eq!(ids, [first, second]);
    assert_eq!(AccountId::new(first.get()), first);
}

#[test]
fn update_of_a_missing_account_reports_false() {
    let (_root, catalog) = new_catalog();
    let updated = catalog
        .update_account(AccountId::new(7), &changes_for("x@example.test"))
        .unwrap();
    assert!(!updated);
}

#[test]
fn update_rewrites_the_editable_fields() {
    let (_root, catalog) = new_catalog();
    let id = catalog
        .create_account(&sample_account("a@example.test"), "x")
        .unwrap();

    assert!(
        catalog
            .update_account(id, &changes_for("new@example.test"))
            .unwrap()
    );

    let record = catalog.account(id).unwrap().unwrap();
    assert_eq!(record.display_name, "Renamed");
    assert_eq!(record.host, "mail.example.test");
    assert_eq!(record.port, 143);
    assert!(!record.use_tls);
    assert_eq!(record.username, "new@example.test");
    assert_eq!(record.provider_id, "generic");
}

#[test]
fn set_credential_replaces_the_password() {
    let (_root, catalog) = new_catalog();
    let id = catalog
        .create_account(&sample_account("a@example.test"), "old")
        .unwrap();

    catalog.set_credential(id, "new").unwrap();

    assert_eq!(stored_password(&catalog), "new");
    assert_eq!(count_rows(&catalog, "credentials"), 1);
}

#[test]
fn delete_of_a_missing_account_reports_false() {
    let (_root, catalog) = new_catalog();
    assert!(!catalog.delete_account(AccountId::new(3)).unwrap());
}

#[test]
fn delete_cascades_and_keeps_messages() {
    let (_root, catalog) = new_catalog();
    let account = catalog
        .create_account(&sample_account("user@example.test"), "pw")
        .unwrap();
    let folder = catalog.folder_record(account, "INBOX", "/").unwrap().id;
    let batch = catalog.begin_batch().unwrap();
    let recorded = record(&batch, &message_ref(1, 10), &text_with_body("alpha"));
    place(&batch, recorded.id, folder, (1, 7));
    batch
        .commit(
            folder,
            FolderMark {
                uid_validity: 7,
                uid_next: 2,
            },
        )
        .unwrap();
    catalog
        .connection()
        .execute(
            "INSERT INTO oauth_tokens (account_id, access_token) VALUES (?1, 'token')",
            [account.get()],
        )
        .unwrap();

    assert!(catalog.delete_account(account).unwrap());

    for table in [
        "accounts",
        "folders",
        "placements",
        "credentials",
        "oauth_tokens",
    ] {
        assert_eq!(count_rows(&catalog, table), 0, "{table}");
    }
    assert_eq!(count_rows(&catalog, "messages"), 1);
}
