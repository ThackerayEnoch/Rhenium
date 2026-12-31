use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use md5::{Digest, Md5};
use rand::rngs::OsRng;
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::config::PasswordPolicyConfig;
use sha1::Sha1;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use subtle::ConstantTimeEq;
use tokio::{sync::OwnedSemaphorePermit, task::JoinHandle};

pub const ARGON2_MEMORY_KIB: u32 = 19_456;
pub const ARGON2_TIME_COST: u32 = 2;
pub const ARGON2_PARALLELISM: u32 = 1;
pub const MIN_PASSWORD_LEN: usize = 8;
pub const MAX_PASSWORD_LEN: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyOutcome {
    Verified,
    VerifiedNeedsRehash,
    Invalid,
}

pub fn validate_strong_password(password: &str) -> AppResult<()> {
    validate_strong_password_with_policy(password, PasswordPolicyConfig::default())
}

pub fn validate_strong_password_with_policy(
    password: &str,
    policy: PasswordPolicyConfig,
) -> AppResult<()> {
    policy.validate()?;
    let length = password.len();
    let valid = (policy.min_len..=policy.max_len).contains(&length)
        && password
            .chars()
            .all(|ch| ch.is_ascii() && ch.is_ascii_graphic())
        && password.bytes().any(|byte| byte.is_ascii_alphabetic())
        && password.bytes().any(|byte| byte.is_ascii_digit());
    if valid {
        Ok(())
    } else {
        Err(AppError::biz(
            ErrorCode::ValidationFailed,
            format!(
                "密码长度需为 {} 至 {} 位，且包含字母和数字",
                policy.min_len, policy.max_len
            ),
        ))
    }
}

fn hash_password_sync(password: &str) -> AppResult<String> {
    if password.is_empty() {
        return Err(AppError::biz(ErrorCode::ValidationFailed, "密码不能为空"));
    }
    let params = Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_TIME_COST,
        ARGON2_PARALLELISM,
        None,
    )
    .map_err(AppError::internal)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let salt = SaltString::generate(&mut OsRng);
    argon2
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(AppError::internal)
}

pub async fn hash_password(password: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || hash_password_sync(&password))
        .await
        .map_err(AppError::internal)?
}

pub async fn hash_password_with_permit(
    password: String,
    permit: OwnedSemaphorePermit,
) -> AppResult<String> {
    spawn_password_hash(permit, move || hash_password_sync(&password))
        .await
        .map_err(AppError::internal)?
}

/// Signal a batch failure before the blocking job releases its permit.
pub async fn hash_password_with_failure_flag(
    password: String,
    permit: OwnedSemaphorePermit,
    failed: Arc<AtomicBool>,
) -> AppResult<String> {
    spawn_password_hash(permit, move || {
        // Drop before the permit, including if the worker unwinds.
        let mut failure = HashJobFailure {
            failed: &failed,
            succeeded: false,
        };
        let result = hash_password_sync(&password);
        failure.succeeded = result.is_ok();
        result
    })
    .await
    .map_err(AppError::internal)?
}

struct HashJobFailure<'a> {
    failed: &'a AtomicBool,
    succeeded: bool,
}

impl Drop for HashJobFailure<'_> {
    fn drop(&mut self) {
        if !self.succeeded {
            self.failed.store(true, Ordering::Release);
        }
    }
}

#[cfg(feature = "test-batch-hashing")]
#[doc(hidden)]
pub fn hash_password_sync_for_test(password: &str) -> AppResult<String> {
    hash_password_sync(password)
}

fn spawn_password_hash(
    permit: OwnedSemaphorePermit,
    hash: impl FnOnce() -> AppResult<String> + Send + 'static,
) -> JoinHandle<AppResult<String>> {
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        hash()
    })
}

fn verify_password_sync(password: &str, stored: &str) -> VerifyOutcome {
    if password.is_empty() || stored.is_empty() {
        return VerifyOutcome::Invalid;
    }
    if let Some(encoded) = stored.strip_prefix("{argon2}") {
        return verify_argon2(password, encoded, true);
    }
    if stored.starts_with("$argon2") {
        return verify_argon2(password, stored, false);
    }
    if let Some(encoded) = stored.strip_prefix("{bcrypt}") {
        return verify_bcrypt(password, encoded);
    }
    if stored.starts_with("$2a$") || stored.starts_with("$2b$") || stored.starts_with("$2y$") {
        return verify_bcrypt(password, stored);
    }
    if let Some(encoded) = stored.strip_prefix("{md5}") {
        return verify_legacy_md5(password, encoded);
    }
    if stored.len() == 32 && stored.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return verify_raw_md5(password, stored);
    }
    VerifyOutcome::Invalid
}

pub async fn verify_password(password: String, stored: String) -> AppResult<VerifyOutcome> {
    tokio::task::spawn_blocking(move || verify_password_sync(&password, &stored))
        .await
        .map_err(AppError::internal)
}

fn verify_argon2(password: &str, encoded: &str, prefixed: bool) -> VerifyOutcome {
    let Ok(parsed) = PasswordHash::new(encoded) else {
        return VerifyOutcome::Invalid;
    };
    let algorithm = match parsed.algorithm.as_str() {
        "argon2id" => Algorithm::Argon2id,
        "argon2i" => Algorithm::Argon2i,
        "argon2d" => Algorithm::Argon2d,
        _ => return VerifyOutcome::Invalid,
    };
    let verifier = Argon2::new(algorithm, Version::V0x13, Params::default());
    if verifier
        .verify_password(password.as_bytes(), &parsed)
        .is_err()
    {
        return VerifyOutcome::Invalid;
    }
    let current = !prefixed
        && algorithm == Algorithm::Argon2id
        && parsed.version == Some(19)
        && parsed
            .params
            .get_decimal("m")
            .is_some_and(|v| v >= ARGON2_MEMORY_KIB)
        && parsed
            .params
            .get_decimal("t")
            .is_some_and(|v| v >= ARGON2_TIME_COST)
        && parsed
            .params
            .get_decimal("p")
            .is_some_and(|v| v >= ARGON2_PARALLELISM);
    if current {
        VerifyOutcome::Verified
    } else {
        VerifyOutcome::VerifiedNeedsRehash
    }
}

fn verify_bcrypt(password: &str, encoded: &str) -> VerifyOutcome {
    match bcrypt::verify(password, encoded) {
        Ok(true) => VerifyOutcome::VerifiedNeedsRehash,
        Ok(false) | Err(_) => VerifyOutcome::Invalid,
    }
}

fn verify_legacy_md5(password: &str, encoded: &str) -> VerifyOutcome {
    let Ok(decoded) = STANDARD.decode(encoded) else {
        return VerifyOutcome::Invalid;
    };
    if !(21..=64).contains(&decoded.len()) {
        return VerifyOutcome::Invalid;
    }
    let (expected, salt) = decoded.split_at(20);
    let md5_hex = format!("{:x}", Md5::digest(password.as_bytes()));
    let mut input = Vec::with_capacity(md5_hex.len() + salt.len());
    input.extend_from_slice(md5_hex.as_bytes());
    input.extend_from_slice(salt);
    let actual = Sha1::digest(input);
    if bool::from(actual.as_slice().ct_eq(expected)) {
        VerifyOutcome::VerifiedNeedsRehash
    } else {
        VerifyOutcome::Invalid
    }
}

fn verify_raw_md5(password: &str, encoded: &str) -> VerifyOutcome {
    let mut expected = [0_u8; 16];
    let (pairs, remainder) = encoded.as_bytes().as_chunks::<2>();
    if pairs.len() != expected.len() || !remainder.is_empty() {
        return VerifyOutcome::Invalid;
    }
    for (index, pair) in pairs.iter().enumerate() {
        let Some(high) = hex_value(pair[0]) else {
            return VerifyOutcome::Invalid;
        };
        let Some(low) = hex_value(pair[1]) else {
            return VerifyOutcome::Invalid;
        };
        expected[index] = (high << 4) | low;
    }
    let actual = Md5::digest(password.as_bytes());
    if bool::from(actual.as_slice().ct_eq(&expected)) {
        VerifyOutcome::VerifiedNeedsRehash
    } else {
        VerifyOutcome::Invalid
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
#[path = "password_tests.rs"]
mod password_tests;
