use super::entry::AuthMethod;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CatalogError {
    #[error("provider catalog does not match the schema: {0}")]
    Schema(#[from] toml::de::Error),
    #[error("provider id {0:?} is listed more than once")]
    DuplicateId(String),
    #[error("domain {0:?} is listed more than once")]
    DuplicateDomain(String),
    #[error("provider {id:?} is invalid: {problem}")]
    InvalidEntry { id: String, problem: EntryProblem },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EntryProblem {
    #[error("id must start with a lowercase letter and contain only a-z, 0-9 and _")]
    InvalidId,
    #[error("display name is blank")]
    BlankDisplayName,
    #[error("domain {0:?} is not a lowercase host name with two or more labels")]
    InvalidDomain(String),
    #[error("IMAP host {0:?} is not a lowercase host name")]
    InvalidHost(String),
    #[error("domains are listed without an IMAP server")]
    DomainsWithoutServer,
    #[error("no auth method is listed")]
    NoAuthMethods,
    #[error("auth method {0:?} is listed twice")]
    RepeatedAuthMethod(AuthMethod),
    #[error("help URL {0:?} is not an https URL")]
    InsecureHelpUrl(String),
}
