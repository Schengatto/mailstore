mod entry;
mod error;
mod host;
mod oauth_validation;
mod validation;

use std::collections::{HashMap, HashSet};

use serde::de::Error as _;

use entry::CatalogFile;
pub use entry::{AuthMethod, ImapServer, OAuthClientKind, OAuthEndpoints, Provider, TlsMode};
pub use error::{CatalogError, EntryProblem};
pub use host::is_valid_host_name;
use validation::validate_provider;

const EMBEDDED_CATALOG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../providers/catalog.toml"
));

#[derive(Debug, Clone)]
pub struct ProviderCatalog {
    providers: Vec<Provider>,
    by_domain: HashMap<String, usize>,
}

impl ProviderCatalog {
    pub fn embedded() -> Result<Self, CatalogError> {
        Self::from_toml(EMBEDDED_CATALOG)
    }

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
            by_domain,
        })
    }

    pub fn providers(&self) -> &[Provider] {
        &self.providers
    }

    pub fn by_id(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|provider| provider.id == id)
    }

    pub fn resolve_domain(&self, domain: &str) -> Option<&Provider> {
        let index = self.by_domain.get(&normalized_domain(domain))?;
        self.providers.get(*index)
    }

    pub fn resolve_email(&self, address: &str) -> Option<&Provider> {
        let (_, domain) = address.trim().rsplit_once('@')?;
        self.resolve_domain(domain)
    }
}

fn normalized_domain(domain: &str) -> String {
    let trimmed = domain.trim();
    trimmed
        .strip_suffix('.')
        .unwrap_or(trimmed)
        .to_ascii_lowercase()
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
