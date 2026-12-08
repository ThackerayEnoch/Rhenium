use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use md5::{Digest, Md5};
use rand::rngs::OsRng;
use rhenium_core::{AppError, AppResult, ErrorCode};
use sha1::Sha1;
use subtle::ConstantTimeEq;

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
    let bytes = password.as_bytes();
    let valid = (MIN_PASSWORD_LEN..=MAX_PASSWORD_LEN).contains(&bytes.len())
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
            "密码长度需为 8 至 64 位，且包含字母和数字",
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
mod tests {
    use super::{
        hash_password, hash_password_sync, validate_strong_password, verify_password,
        verify_password_sync, VerifyOutcome,
    };
    use rhenium_core::{AppError, ErrorCode};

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
        let weak =
            "$argon2id$v=19$m=8,t=1,p=1$c2FsdDEyMzQ$pwb8uLh8L3wEbPOlULKaTQGwuXfFBTVMB3vGC/DNb4E";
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
}
