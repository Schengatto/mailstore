use super::tests::{changes_for, stored_password};
use crate::catalog::AccountId;
use crate::catalog::writes::tests::{count_rows, new_catalog, sample_account};

#[test]
fn update_with_credential_writes_row_and_password_together() {
    let (_root, catalog) = new_catalog();
    let id = catalog
        .create_account(&sample_account("a@example.test"), "old")
        .unwrap();

    let updated = catalog
        .update_account_with_credential(id, &changes_for("new@example.test"), Some("new"))
        .unwrap();

    assert!(updated);
    assert_eq!(
        catalog.account(id).unwrap().unwrap().username,
        "new@example.test"
    );
    assert_eq!(stored_password(&catalog), "new");
}

#[test]
fn update_with_credential_keeps_the_password_when_none_is_given() {
    let (_root, catalog) = new_catalog();
    let id = catalog
        .create_account(&sample_account("a@example.test"), "old")
        .unwrap();

    catalog
        .update_account_with_credential(id, &changes_for("new@example.test"), None)
        .unwrap();

    assert_eq!(stored_password(&catalog), "old");
}

#[test]
fn update_with_credential_of_a_missing_account_writes_nothing() {
    let (_root, catalog) = new_catalog();

    let updated = catalog
        .update_account_with_credential(AccountId(7), &changes_for("x@example.test"), Some("x"))
        .unwrap();

    assert!(!updated);
    assert_eq!(count_rows(&catalog, "credentials"), 0);
}

#[test]
fn failed_credential_write_rolls_back_the_account_row() {
    let (_root, catalog) = new_catalog();
    let id = catalog
        .create_account(&sample_account("a@example.test"), "old")
        .unwrap();
    catalog
        .connection()
        .execute_batch(
            "CREATE TRIGGER reject_credential BEFORE UPDATE ON credentials              BEGIN SELECT RAISE(ABORT, 'rejected'); END;",
        )
        .unwrap();

    let result =
        catalog.update_account_with_credential(id, &changes_for("new@example.test"), Some("new"));

    assert!(result.is_err());
    assert_eq!(
        catalog.account(id).unwrap().unwrap().username,
        "a@example.test"
    );
    assert_eq!(stored_password(&catalog), "old");
}
