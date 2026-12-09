use rand::{rngs::OsRng, seq::SliceRandom};
use rhenium_auth::{validate_strong_password_with_policy, PasswordPolicyConfig};
use rhenium_core::{AppError, AppResult};

const PASSWORD_CLASSES: [&[u8]; 4] = [
    b"ABCDEFGHJKLMNPQRSTUVWXYZ",
    b"abcdefghijkmnopqrstuvwxyz",
    b"23456789",
    b"!@#$%^&*()-_=+",
];

pub fn generate_password(policy: PasswordPolicyConfig) -> AppResult<String> {
    policy.validate()?;
    let length = policy.min_len.max(12).min(policy.max_len);
    let mut password = Vec::with_capacity(length);
    for class in PASSWORD_CLASSES {
        password.push(random_character(class)?);
    }
    while password.len() < length {
        password.push(random_character(PASSWORD_ALPHABET)?);
    }
    password.shuffle(&mut OsRng);
    let password = String::from_utf8(password).map_err(AppError::internal)?;
    validate_strong_password_with_policy(&password, policy)?;
    Ok(password)
}

fn random_character(class: &[u8]) -> AppResult<u8> {
    class
        .choose(&mut OsRng)
        .copied()
        .ok_or_else(|| AppError::internal("password character class cannot be empty"))
}

const PASSWORD_ALPHABET: &[u8] =
    b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*()-_=+";

pub fn duplicate_username(usernames: &[String]) -> Option<String> {
    let mut seen = std::collections::HashSet::with_capacity(usernames.len());
    usernames
        .iter()
        .map(|username| username.trim().to_ascii_lowercase())
        .find(|username| !seen.insert(username.clone()))
}
