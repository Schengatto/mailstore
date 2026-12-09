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
    #[error("oauth2 is listed as an auth method without oauth endpoints")]
    MissingOAuthEndpoints,
    #[error("oauth endpoints are present without oauth2 as an auth method")]
    OAuthWithoutMethod,
    #[error("oauth URL {0:?} is not an https URL")]
    InsecureOAuthUrl(String),
    #[error(
        "oauth URL {0:?} is not a plain URL with a host, without credentials, query or fragment"
    )]
    InvalidOAuthUrl(String),
    #[error("no oauth scope is listed")]
    NoOAuthScopes,
    #[error("oauth scope {0:?} is empty, repeated or has characters outside RFC 6749 section 3.3")]
    InvalidOAuthScope(String),
    #[error("authorization parameter {0:?} is reserved for the sign-in flow")]
    ReservedAuthorizationParameter(String),
}
