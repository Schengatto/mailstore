use std::sync::Arc;

use mailstore_store::{BlobSealing, CatalogKey};
use mailstore_vault::{
    ArchiveId, Credential, Dek, Subkeys, VaultHeader, VaultMode, derive_subkeys,
};

use crate::error::CoreError;

#[derive(Clone, Debug)]
pub struct UnlockedVault {
    archive_id: ArchiveId,
    subkeys: Option<Arc<Subkeys>>,
}

impl UnlockedVault {
    pub(crate) fn encrypted(
        header: &VaultHeader,
        credential: Credential<'_>,
    ) -> Result<Self, CoreError> {
        let dek = header.unlock(credential)?;
        Self::from_dek(header, &dek)
    }

    pub(crate) fn from_dek(header: &VaultHeader, dek: &Dek) -> Result<Self, CoreError> {
        let subkeys = derive_subkeys(dek, header.archive_id())?;
        Ok(Self {
            archive_id: *header.archive_id(),
            subkeys: Some(Arc::new(subkeys)),
        })
    }

    pub(crate) fn plaintext(header: &VaultHeader) -> Result<Self, CoreError> {
        match header.mode() {
            VaultMode::Plaintext => Ok(Self {
                archive_id: *header.archive_id(),
                subkeys: None,
            }),
            VaultMode::Encrypted => Err(CoreError::CredentialRequired),
        }
    }

    pub fn archive_id(&self) -> &ArchiveId {
        &self.archive_id
    }

    pub fn subkeys(&self) -> Option<&Subkeys> {
        self.subkeys.as_deref()
    }

    pub fn blob_sealing(&self) -> BlobSealing<'_> {
        match &self.subkeys {
            Some(subkeys) => BlobSealing::Encrypted {
                subkeys,
                archive_id: &self.archive_id,
            },
            None => BlobSealing::Plaintext,
        }
    }

    pub fn catalog_key(&self) -> CatalogKey<'_> {
        match &self.subkeys {
            Some(subkeys) => CatalogKey::Encrypted(subkeys.db_key()),
            None => CatalogKey::Plaintext,
        }
    }
}
