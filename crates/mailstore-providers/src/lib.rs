mod catalog;

pub use catalog::{
    AuthMethod, CatalogError, EntryProblem, ImapServer, Provider, ProviderCatalog, TlsMode,
    is_valid_host_name,
};
