use zeroize::Zeroizing;

use crate::error::LegacyError;

const KEY_LENGTH: usize = 32;
const MAX_N: u32 = 1 << 20;
const MAX_R: u32 = 32;
const MAX_P: u32 = 16;
const MAX_MEMORY_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct ScryptCost {
    log_n: u8,
    r: u32,
    p: u32,
}

impl ScryptCost {
    pub(super) fn new(n: u32, r: u32, p: u32) -> Result<Self, LegacyError> {
        let is_bounded = n.is_power_of_two()
            && (2..=MAX_N).contains(&n)
            && (1..=MAX_R).contains(&r)
            && (1..=MAX_P).contains(&p)
            && 128 * u64::from(n) * u64::from(r) <= MAX_MEMORY_BYTES;
        let log_n = u8::try_from(n.trailing_zeros()).ok();
        match log_n.filter(|_| is_bounded) {
            Some(log_n) => Ok(Self { log_n, r, p }),
            None => Err(LegacyError::ScryptParametersOutOfBounds),
        }
    }

    pub(super) fn derive_key(
        &self,
        password: &[u8],
        salt: &[u8],
    ) -> Result<Zeroizing<[u8; KEY_LENGTH]>, LegacyError> {
        let params = scrypt::Params::new(self.log_n, self.r, self.p)
            .map_err(|_| LegacyError::ScryptParametersOutOfBounds)?;
        let mut key = Zeroizing::new([0; KEY_LENGTH]);
        scrypt::scrypt(password, salt, &params, key.as_mut_slice())
            .map_err(|_| LegacyError::ScryptParametersOutOfBounds)?;
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(test)]
    fn is_rejected(n: u32, r: u32, p: u32) -> bool {
        matches!(
            ScryptCost::new(n, r, p),
            Err(LegacyError::ScryptParametersOutOfBounds)
        )
    }

    #[test]
    fn legacy_writer_cost_and_the_limits_are_accepted() {
        for (n, r, p) in [
            (1 << 17, 8, 1),
            (2, 1, 1),
            (1 << 20, 2, 16),
            (1 << 16, 32, 1),
        ] {
            assert!(!is_rejected(n, r, p), "{n} {r} {p}");
        }
    }

    #[test]
    fn values_outside_the_limits_are_rejected() {
        let costs = [
            (0, 8, 1),
            (1, 8, 1),
            (3, 8, 1),
            (1 << 21, 1, 1),
            (1024, 0, 1),
            (1024, 33, 1),
            (1024, 8, 0),
            (1024, 8, 17),
            (u32::MAX, u32::MAX, u32::MAX),
        ];
        for (n, r, p) in costs {
            assert!(is_rejected(n, r, p), "{n} {r} {p}");
        }
    }

    #[test]
    fn memory_over_the_cap_is_rejected() {
        assert!(is_rejected(1 << 20, 32, 1));
        assert!(is_rejected(1 << 19, 8, 1));
        assert!(!is_rejected(1 << 18, 8, 1));
    }
}
