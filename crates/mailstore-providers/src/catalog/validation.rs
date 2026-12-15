use std::collections::HashSet;

use url::Url;

use super::entry::{AuthMethod, Provider};
use super::error::EntryProblem;
use super::host::is_valid_host_name;
use super::oauth_validation::validate_oauth;

pub(crate) fn validate_provider(provider: &Provider) -> Result<(), EntryProblem> {
    validate_identity(provider)?;
    validate_server(provider)?;
    validate_auth_methods(&provider.auth_methods)?;
    validate_help_url(provider.help_url.as_deref())?;
    validate_oauth(provider)
}

fn validate_identity(provider: &Provider) -> Result<(), EntryProblem> {
    if !is_provider_id(&provider.id) {
        return Err(EntryProblem::InvalidId);
    }
    if provider.display_name.trim().is_empty() {
        return Err(EntryProblem::BlankDisplayName);
    }
    match provider
        .domains
        .iter()
        .find(|domain| !is_email_domain(domain))
    {
        Some(domain) => Err(EntryProblem::InvalidDomain(domain.clone())),
        None => Ok(()),
    }
}

fn validate_server(provider: &Provider) -> Result<(), EntryProblem> {
    match &provider.imap {
        Some(imap) if is_valid_host_name(&imap.host) => Ok(()),
        Some(imap) => Err(EntryProblem::InvalidHost(imap.host.clone())),
        None if provider.domains.is_empty() => Ok(()),
        None => Err(EntryProblem::DomainsWithoutServer),
    }
}

fn validate_auth_methods(methods: &[AuthMethod]) -> Result<(), EntryProblem> {
    if methods.is_empty() {
        return Err(EntryProblem::NoAuthMethods);
    }
    let mut seen = HashSet::new();
    match methods.iter().find(|method| !seen.insert(**method)) {
        Some(method) => Err(EntryProblem::RepeatedAuthMethod(*method)),
        None => Ok(()),
    }
}

fn validate_help_url(help_url: Option<&str>) -> Result<(), EntryProblem> {
    let Some(text) = help_url else {
        return Ok(());
    };
    let is_secure = Url::parse(text).is_ok_and(|url| {
        url.scheme() == "https" && url.host_str().is_some_and(|host| !host.is_empty())
    });
    if is_secure {
        Ok(())
    } else {
        Err(EntryProblem::InsecureHelpUrl(text.to_owned()))
    }
}

fn is_provider_id(id: &str) -> bool {
    let mut characters = id.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_email_domain(text: &str) -> bool {
    is_valid_host_name(text) && text.contains('.')
}
