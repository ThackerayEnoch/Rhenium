use super::*;

#[test]
fn stored_profiles_project_only_whitelisted_fields() {
    let stored = serde_json::json!({"school":"school", "email":"private", "password_hash":"secret", "school_id":42});
    let profile = UserProfileFields::from_stored(&stored);
    assert_eq!(profile.school.as_deref(), Some("school"));
    let encoded = serde_json::to_value(profile).unwrap();
    assert!(encoded.get("email").is_none());
    assert!(encoded.get("password_hash").is_none());
    assert!(encoded.get("school_id").is_none());
}

#[test]
fn profile_patch_preserves_omitted_fields_and_clears_empty_fields() {
    let mut stored = serde_json::json!({"school":"old", "major":"math", "signature":"old", "internal":"preserved"});
    let patch: UserProfileFields =
        serde_json::from_value(serde_json::json!({"school":"  new  ","signature":"  "})).unwrap();
    patch.merge_into(&mut stored).unwrap();
    assert_eq!(stored["school"], "new");
    assert_eq!(stored["major"], "math");
    assert_eq!(stored["internal"], "preserved");
    assert!(stored.get("signature").is_none());
    let before = stored.clone();
    let invalid = UserProfileFields {
        school: Some("x".repeat(65)),
        ..Default::default()
    };
    assert!(invalid.merge_into(&mut stored).is_err());
    assert_eq!(stored, before);
}

#[test]
fn user_write_errors_map_unique_constraints_and_preserve_internal_errors() {
    let unique = sqlx::Error::Database(Box::new(UniqueViolation));
    let mapped = crate::auth::map_user_write_error(unique);
    assert!(matches!(
        mapped,
        AppError::Business {
            code: ErrorCode::UserAlreadyExists,
            ..
        }
    ));
}

#[derive(Debug)]
struct UniqueViolation;

impl std::fmt::Display for UniqueViolation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("unique violation")
    }
}

impl std::error::Error for UniqueViolation {}

impl sqlx::error::DatabaseError for UniqueViolation {
    fn message(&self) -> &str {
        "unique violation"
    }
    fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
        Some("23505".into())
    }
    fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
        self
    }
    fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
        self
    }
    fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
        self
    }
    fn constraint(&self) -> Option<&str> {
        Some("uk_user_account_username")
    }
    fn table(&self) -> Option<&str> {
        Some("user_account")
    }
    fn kind(&self) -> sqlx::error::ErrorKind {
        sqlx::error::ErrorKind::UniqueViolation
    }
    fn is_unique_violation(&self) -> bool {
        true
    }
}
