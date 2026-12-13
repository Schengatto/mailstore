#[cfg(test)]
mod support;

use mailstore_core::accounts::{self, AccountInput, Security, ServerInput};
use mailstore_core::{CoreError, InputField, Protection, VaultSession};
use mailstore_providers::ProviderCatalog;
use secrecy::SecretString;
use support::archive::{FakeClock, installed_session};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    _scratch: TempDir,
    session: VaultSession<FakeClock>,
    providers: ProviderCatalog,
}

#[cfg(test)]
fn fixture() -> Fixture {
    let root = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let session = installed_session(root.path(), scratch.path(), Protection::Plaintext);
    Fixture {
        _root: root,
        _scratch: scratch,
        session,
        providers: ProviderCatalog::embedded().unwrap(),
    }
}

#[cfg(test)]
fn valid_server() -> ServerInput<'static> {
    ServerInput {
        host: "mail.example.test",
        port: 993,
        security: Security::Tls,
    }
}

#[cfg(test)]
fn rejection_of(fixture: &mut Fixture, input: &AccountInput<'_>) -> Option<InputField> {
    let access = fixture.session.archive().unwrap();
    match accounts::create(&access, &fixture.providers, input) {
        Err(CoreError::InvalidInput(field)) => Some(field),
        Err(other) => panic!("unexpected error {other:?}"),
        Ok(_) => None,
    }
}

#[cfg(test)]
fn base<'a>(password: &'a SecretString) -> AccountInput<'a> {
    AccountInput {
        provider_id: "generic",
        display_name: "Work",
        username: "user@example.test",
        password,
        server: Some(valid_server()),
    }
}

#[test]
fn generic_provider_requires_a_server() {
    let mut fixture = fixture();
    let password = SecretString::from("secret");
    let input = AccountInput {
        server: None,
        ..base(&password)
    };

    assert_eq!(rejection_of(&mut fixture, &input), Some(InputField::Server));
}

#[test]
fn catalog_provider_refuses_a_server() {
    let mut fixture = fixture();
    let password = SecretString::from("secret");
    let input = AccountInput {
        provider_id: "gmail",
        ..base(&password)
    };

    assert_eq!(rejection_of(&mut fixture, &input), Some(InputField::Server));
}

#[test]
fn unknown_provider_is_reported_and_a_blank_one_is_invalid() {
    let mut fixture = fixture();
    let password = SecretString::from("secret");
    let unknown = AccountInput {
        provider_id: "no-such-provider",
        ..base(&password)
    };
    let blank = AccountInput {
        provider_id: "  ",
        ..base(&password)
    };

    let access = fixture.session.archive().unwrap();
    assert!(matches!(
        accounts::create(&access, &fixture.providers, &unknown),
        Err(CoreError::UnknownProvider)
    ));
    assert_eq!(
        rejection_of(&mut fixture, &blank),
        Some(InputField::ProviderId)
    );
}

#[test]
fn host_and_port_follow_the_provider_host_rules() {
    let mut fixture = fixture();
    let password = SecretString::from("secret");
    let uppercase = AccountInput {
        server: Some(ServerInput {
            host: "Mail.Example.test",
            ..valid_server()
        }),
        ..base(&password)
    };
    let trailing_dot = AccountInput {
        server: Some(ServerInput {
            host: "mail.example.test.",
            ..valid_server()
        }),
        ..base(&password)
    };
    let zero_port = AccountInput {
        server: Some(ServerInput {
            port: 0,
            ..valid_server()
        }),
        ..base(&password)
    };

    assert_eq!(
        rejection_of(&mut fixture, &uppercase),
        Some(InputField::Host)
    );
    assert_eq!(
        rejection_of(&mut fixture, &trailing_dot),
        Some(InputField::Host)
    );
    assert_eq!(
        rejection_of(&mut fixture, &zero_port),
        Some(InputField::Port)
    );
}

#[test]
fn text_fields_obey_their_length_caps() {
    let mut fixture = fixture();
    let password = SecretString::from("secret");
    let long_name = "n".repeat(201);
    let long_username = "u".repeat(321);
    let long_password = SecretString::from("p".repeat(1025));
    let too_long_name = AccountInput {
        display_name: &long_name,
        ..base(&password)
    };
    let too_long_username = AccountInput {
        username: &long_username,
        ..base(&password)
    };
    let too_long_password = base(&long_password);

    assert_eq!(
        rejection_of(&mut fixture, &too_long_name),
        Some(InputField::DisplayName)
    );
    assert_eq!(
        rejection_of(&mut fixture, &too_long_username),
        Some(InputField::Username)
    );
    assert_eq!(
        rejection_of(&mut fixture, &too_long_password),
        Some(InputField::Password)
    );
}

#[test]
fn text_fields_at_their_caps_are_accepted() {
    let mut fixture = fixture();
    let password = SecretString::from("p".repeat(1024));
    let name = "n".repeat(200);
    let username = "u".repeat(320);
    let input = AccountInput {
        display_name: &name,
        username: &username,
        ..base(&password)
    };

    assert_eq!(rejection_of(&mut fixture, &input), None);
}

#[test]
fn empty_and_control_character_fields_are_rejected() {
    let mut fixture = fixture();
    let password = SecretString::from("secret");
    let empty_password = SecretString::from("");
    let empty_name = AccountInput {
        display_name: " ",
        ..base(&password)
    };
    let control_username = AccountInput {
        username: "user\n@example.test",
        ..base(&password)
    };

    assert_eq!(
        rejection_of(&mut fixture, &empty_name),
        Some(InputField::DisplayName)
    );
    assert_eq!(
        rejection_of(&mut fixture, &control_username),
        Some(InputField::Username)
    );
    assert_eq!(
        rejection_of(&mut fixture, &base(&empty_password)),
        Some(InputField::Password)
    );
}
