use secrecy::{ExposeSecretMut, SecretBox};

use crate::error::VaultError;

pub(crate) fn init_secret_bytes<const N: usize>(
    fill: impl FnOnce(&mut [u8; N]) -> Result<(), VaultError>,
) -> Result<SecretBox<[u8; N]>, VaultError> {
    let mut secret = SecretBox::new(Box::new([0u8; N]));
    fill(secret.expose_secret_mut())?;
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::*;

    #[test]
    fn fill_writes_straight_into_the_secret() {
        let secret = init_secret_bytes::<4>(|bytes| {
            bytes.copy_from_slice(&[1, 2, 3, 4]);
            Ok(())
        })
        .unwrap();
        assert_eq!(secret.expose_secret(), &[1, 2, 3, 4]);
    }

    #[test]
    fn fill_failure_returns_the_error() {
        let result = init_secret_bytes::<4>(|_| Err(VaultError::RandomUnavailable));
        assert!(matches!(result, Err(VaultError::RandomUnavailable)));
    }
}
