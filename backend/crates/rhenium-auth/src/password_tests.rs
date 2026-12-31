use super::{
    hash_password, hash_password_sync, validate_strong_password,
    validate_strong_password_with_policy, verify_password, verify_password_sync, VerifyOutcome,
};
use rhenium_core::{AppError, ErrorCode};
use rhenium_infra::config::PasswordPolicyConfig;

#[tokio::test]
async fn cancelling_hash_waiter_keeps_permit_until_blocking_job_exits() {
    use std::{sync::Arc, time::Duration};
    use tokio::sync::{oneshot, Semaphore};

    let permits = Arc::new(Semaphore::new(1));
    let permit = permits.clone().acquire_owned().await.unwrap();
    let (started_tx, started_rx) = oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let waiter = tokio::spawn(async move {
        super::spawn_password_hash(permit, move || {
            let _ = started_tx.send(());
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            hash_password_sync("Test1234")
        })
        .await
    });
    started_rx.await.unwrap();
    waiter.abort();
    assert!(waiter.await.unwrap_err().is_cancelled());
    assert_eq!(permits.available_permits(), 0);
    release_tx.send(()).unwrap();
    let permit = tokio::time::timeout(Duration::from_secs(10), permits.clone().acquire_owned())
        .await
        .unwrap()
        .unwrap();
    drop(permit);
    assert_eq!(permits.available_permits(), 1);
}

#[test]
fn argon_hashes_are_phc_random_and_verify() {
    let first = hash_password_sync("Test1234").expect("hash succeeds");
    let second = hash_password_sync("Test1234").expect("hash succeeds");
    assert!(first.starts_with("$argon2id$v=19$"));
    assert_ne!(first, second);
    assert_eq!(
        verify_password_sync("Test1234", &first),
        VerifyOutcome::Verified
    );
    assert_eq!(
        verify_password_sync("Wrong123", &first),
        VerifyOutcome::Invalid
    );
}

#[tokio::test]
async fn async_hash_and_verify_offload_and_round_trip() {
    let hash = hash_password("Test1234".to_owned())
        .await
        .expect("hash succeeds");
    assert!(hash.starts_with("$argon2id$v=19$"));
    assert_eq!(
        verify_password("Test1234".to_owned(), hash)
            .await
            .expect("verify succeeds"),
        VerifyOutcome::Verified
    );
}

#[test]
fn argon_weak_cost_and_prefixed_hash_require_rehash() {
    let weak = "$argon2id$v=19$m=8,t=1,p=1$c2FsdDEyMzQ$pwb8uLh8L3wEbPOlULKaTQGwuXfFBTVMB3vGC/DNb4E";
    assert_eq!(
        verify_password_sync("Test1234", weak),
        VerifyOutcome::VerifiedNeedsRehash
    );
    let current = hash_password_sync("Test1234").expect("hash succeeds");
    assert_eq!(
        verify_password_sync("Test1234", &format!("{{argon2}}{current}")),
        VerifyOutcome::VerifiedNeedsRehash
    );
}

#[test]
fn bcrypt_formats_verify_and_require_rehash() {
    const BCRYPT: &str = "$2b$04$JaFmJV.bmDADogDtcmHvaOgG1Rkoyvy/QsM0WD54T8fteW1qMTlPi";
    assert_eq!(
        verify_password_sync("Test1234", BCRYPT),
        VerifyOutcome::VerifiedNeedsRehash
    );
    assert_eq!(
        verify_password_sync("Test1234", &BCRYPT.replacen("$2b$", "$2a$", 1)),
        VerifyOutcome::VerifiedNeedsRehash
    );
    assert_eq!(
        verify_password_sync("Test1234", &BCRYPT.replacen("$2b$", "$2y$", 1)),
        VerifyOutcome::VerifiedNeedsRehash
    );
    assert_eq!(
        verify_password_sync("Test1234", &format!("{{bcrypt}}{BCRYPT}")),
        VerifyOutcome::VerifiedNeedsRehash
    );
    assert_eq!(
        verify_password_sync("Wrong123", BCRYPT),
        VerifyOutcome::Invalid
    );
    assert_eq!(
        verify_password_sync("Wrong123", &format!("{{bcrypt}}{BCRYPT}")),
        VerifyOutcome::Invalid
    );
}

#[test]
fn legacy_md5_formats_match_independent_vectors() {
    assert_eq!(
        verify_password_sync("Test1234", "{md5}nAfgrBQwT2mz649OfPrBv+1qmDFhYjEy"),
        VerifyOutcome::VerifiedNeedsRehash
    );
    assert_eq!(
        verify_password_sync("Wrong123", "{md5}nAfgrBQwT2mz649OfPrBv+1qmDFhYjEy"),
        VerifyOutcome::Invalid
    );
    assert_eq!(
        verify_password_sync("Test1234", "2c9341ca4cf3d87b9e4eb905d6a3ec45"),
        VerifyOutcome::VerifiedNeedsRehash
    );
    assert_eq!(
        verify_password_sync("Test1234", "2C9341CA4CF3D87B9E4EB905D6A3EC45"),
        VerifyOutcome::VerifiedNeedsRehash
    );
    assert_eq!(
        verify_password_sync("wrong", "2c9341ca4cf3d87b9e4eb905d6a3ec45"),
        VerifyOutcome::Invalid
    );
}

#[test]
fn malformed_empty_and_unknown_hashes_are_invalid() {
    for value in ["", "{md5}YQ==", "{md5}%%%", "{unsupported}hash", "bad"] {
        assert_eq!(
            verify_password_sync("Test1234", value),
            VerifyOutcome::Invalid
        );
    }
    assert_eq!(
        verify_password_sync("", "2c9341ca4cf3d87b9e4eb905d6a3ec45"),
        VerifyOutcome::Invalid
    );
    assert_eq!(verify_password_sync("Test1234", ""), VerifyOutcome::Invalid);
}

#[test]
fn strong_password_validation_checks_bytes_and_character_classes() {
    assert!(validate_strong_password("Test1234").is_ok());
    for password in [
        "short1A",
        "12345678",
        "abcdefgh",
        "Abcdef1 ",
        "Abcdef1\t",
        "Abcdef1\n",
        "Abcdef1\u{1f}",
        "éééé1Aa",
    ] {
        assert!(matches!(
            validate_strong_password(password),
            Err(AppError::Business {
                code: ErrorCode::ValidationFailed,
                ..
            })
        ));
    }
    assert!(validate_strong_password("Abc123!@#").is_ok());
    assert!(validate_strong_password(&("A1".to_owned() + &"x".repeat(62))).is_ok());
    assert!(validate_strong_password(&("A1".to_owned() + &"x".repeat(63))).is_err());
}

#[test]
fn custom_password_policy_enforces_configured_bounds() {
    let policy = PasswordPolicyConfig {
        min_len: 12,
        max_len: 64,
    };
    let ten = "A1xxxxxxxx";
    assert!(matches!(
        validate_strong_password_with_policy(ten, policy),
        Err(AppError::Business {
            code: ErrorCode::ValidationFailed,
            ..
        })
    ));
    assert!(validate_strong_password_with_policy("A1xxxxxxxxxx", policy).is_ok());
    assert!(
        validate_strong_password_with_policy(&format!("A1{}", "x".repeat(63)), policy).is_err()
    );
}

#[test]
fn custom_password_policy_rejects_invalid_bounds() {
    for policy in [
        PasswordPolicyConfig {
            min_len: 7,
            max_len: 64,
        },
        PasswordPolicyConfig {
            min_len: 12,
            max_len: 11,
        },
        PasswordPolicyConfig {
            min_len: 8,
            max_len: 129,
        },
    ] {
        assert!(validate_strong_password_with_policy("A1xxxxxxxxxx", policy).is_err());
    }
}
