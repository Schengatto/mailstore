mod entry;
mod error;

use serde::de::Error as _;

use entry::CatalogFile;
pub use entry::{AuthMethod, ImapServer, Provider, TlsMode};
pub use error::{CatalogError, EntryProblem};

#[derive(Debug, Clone)]
pub struct ProviderCatalog {
    providers: Vec<Provider>,
}

impl ProviderCatalog {
    pub fn from_toml(text: &str) -> Result<Self, CatalogError> {
        let file: CatalogFile = toml::from_str(text)?;
        if file.providers.is_empty() {
            return Err(toml::de::Error::custom("the provider list is empty").into());
        }
        Ok(Self {
            providers: file.providers,
        })
    }

    pub fn providers(&self) -> &[Provider] {
        &self.providers
    }
}
