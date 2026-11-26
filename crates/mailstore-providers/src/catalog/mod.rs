mod entry;
mod error;
mod validation;

use std::collections::{HashMap, HashSet};

use serde::de::Error as _;

use entry::CatalogFile;
pub use entry::{AuthMethod, ImapServer, Provider, TlsMode};
pub use error::{CatalogError, EntryProblem};
use validation::validate_provider;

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
        let mut ids = HashSet::new();
        let mut by_domain = HashMap::new();
        for (index, provider) in file.providers.iter().enumerate() {
            validate_provider(provider).map_err(|problem| CatalogError::InvalidEntry {
                id: provider.id.clone(),
                problem,
            })?;
            if !ids.insert(provider.id.as_str()) {
                return Err(CatalogError::DuplicateId(provider.id.clone()));
            }
            index_domains(&mut by_domain, (index, provider))?;
        }
        Ok(Self {
            providers: file.providers,
        })
    }

    pub fn providers(&self) -> &[Provider] {
        &self.providers
    }
}

fn index_domains(
    by_domain: &mut HashMap<String, usize>,
    (index, provider): (usize, &Provider),
) -> Result<(), CatalogError> {
    for domain in &provider.domains {
        if by_domain.insert(domain.clone(), index).is_some() {
            return Err(CatalogError::DuplicateDomain(domain.clone()));
        }
    }
    Ok(())
}
