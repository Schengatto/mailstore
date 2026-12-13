#[cfg(test)]
mod support;

use mailstore_core::Protection;
use mailstore_core::settings::{self, SettingUpdate, Theme};
use support::archive::installed_session;
use tempfile::TempDir;

#[test]
fn a_fresh_archive_has_no_theme() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let mut session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    let access = session.archive().unwrap();

    assert_eq!(settings::get(&access).unwrap().theme, None);
}

#[test]
fn a_stored_theme_reads_back() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let mut session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    let access = session.archive().unwrap();

    let updated = settings::set(&access, SettingUpdate::Theme(Theme::Dark)).unwrap();
    let reread = settings::get(&access).unwrap();
    settings::set(&access, SettingUpdate::Theme(Theme::Light)).unwrap();

    assert_eq!(updated.theme, Some(Theme::Dark));
    assert_eq!(reread.theme, Some(Theme::Dark));
    assert_eq!(settings::get(&access).unwrap().theme, Some(Theme::Light));
}

#[test]
fn a_stored_garbage_value_reads_as_none() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let mut session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    let access = session.archive().unwrap();
    access
        .catalog()
        .unwrap()
        .put_setting("theme", "solarized")
        .unwrap();

    assert_eq!(settings::get(&access).unwrap().theme, None);
}

#[test]
fn settings_persist_in_an_encrypted_archive() {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let password = secrecy::SecretString::from("correct horse");
    let protection = Protection::Password(&password, support::TEST_PARAMS);
    let mut session = installed_session(root.path(), scratch.path(), protection);
    let access = session.archive().unwrap();

    settings::set(&access, SettingUpdate::Theme(Theme::Dark)).unwrap();

    assert_eq!(settings::get(&access).unwrap().theme, Some(Theme::Dark));
}
