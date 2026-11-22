use std::time::Duration;

use mailstore_vault::{Argon2idParams, VaultError, calibrate, measure_default_cost};

fn params(memory_kib: u32, iterations: u32, parallelism: u32) -> Argon2idParams {
    Argon2idParams {
        memory_kib,
        iterations,
        parallelism,
    }
}

#[test]
fn calibrate_scales_iterations_to_one_second() {
    assert_eq!(calibrate(Duration::from_millis(500)).iterations, 6);
    assert_eq!(calibrate(Duration::from_millis(1000)).iterations, 3);
}

#[test]
fn calibrate_never_goes_below_default_iterations() {
    assert_eq!(calibrate(Duration::from_millis(2000)).iterations, 3);
}

#[test]
fn calibrate_caps_iterations_on_fast_devices() {
    assert_eq!(calibrate(Duration::from_millis(100)).iterations, 12);
    assert_eq!(calibrate(Duration::ZERO).iterations, 12);
}

#[test]
fn calibrate_keeps_default_memory_and_parallelism() {
    let calibrated = calibrate(Duration::from_millis(400));
    assert_eq!(calibrated.memory_kib, 65_536);
    assert_eq!(calibrated.parallelism, 1);
}

#[test]
fn measure_default_cost_returns_positive_duration() {
    assert!(measure_default_cost().unwrap() > Duration::ZERO);
}

#[test]
fn validate_accepts_default_and_bounds() {
    for accepted in [
        Argon2idParams::DEFAULT,
        params(19_456, 1, 1),
        params(262_144, 16, 4),
    ] {
        assert!(accepted.validate().is_ok(), "{accepted:?}");
    }
}

#[test]
fn validate_rejects_out_of_bounds_params() {
    let rejected = [
        params(19_455, 3, 1),
        params(262_145, 3, 1),
        params(65_536, 0, 1),
        params(65_536, 17, 1),
        params(65_536, 3, 0),
        params(65_536, 3, 5),
    ];
    for candidate in rejected {
        assert!(
            matches!(candidate.validate(), Err(VaultError::KdfParamsOutOfBounds)),
            "{candidate:?}"
        );
    }
}
