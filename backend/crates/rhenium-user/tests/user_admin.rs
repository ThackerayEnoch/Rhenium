use rhenium_auth::PasswordPolicyConfig;
use rhenium_user::{admin::import, ip_policy::parse_ip_batch, rbac};

#[test]
fn generated_passwords_cover_supported_length_policies_and_character_classes() {
    // The policy exposes length bounds. Its validator always requires letters
    // and digits, and generation additionally guarantees both cases and symbols.
    for (min_len, max_len, expected) in [
        (8, 8, 8),
        (8, 10, 10),
        (8, 11, 11),
        (8, 12, 12),
        (8, 64, 12),
        (12, 12, 12),
        (16, 32, 16),
        (128, 128, 128),
    ] {
        let policy = PasswordPolicyConfig { min_len, max_len };
        for _ in 0..8 {
            let password = import::generate_password(policy).unwrap();
            assert_eq!(password.len(), expected);
            assert!(password.bytes().any(|byte| byte.is_ascii_uppercase()));
            assert!(password.bytes().any(|byte| byte.is_ascii_lowercase()));
            assert!(password.bytes().any(|byte| byte.is_ascii_digit()));
            assert!(password.bytes().any(|byte| byte.is_ascii_punctuation()));
            assert!(rhenium_auth::validate_strong_password_with_policy(&password, policy).is_ok());
        }
    }
}

#[test]
fn generated_passwords_reject_invalid_configuration_before_sampling() {
    for (min_len, max_len) in [(0, 64), (7, 64), (8, 7), (16, 10), (8, 129)] {
        let policy = PasswordPolicyConfig { min_len, max_len };
        assert!(policy.validate().is_err());
        assert!(import::generate_password(policy).is_err());
    }
}

#[test]
fn batch_username_duplicate_detection_is_case_and_whitespace_normalized() {
    let usernames = vec!["Alice".to_owned(), " bob ".to_owned(), "alice ".to_owned()];
    assert_eq!(
        import::duplicate_username(&usernames).as_deref(),
        Some("alice")
    );
    assert!(import::duplicate_username(&["alice".to_owned(), "bob".to_owned()]).is_none());
}

#[test]
fn role_assignment_requires_management_role_and_respects_protected_roles() {
    let admin = ["admin".to_owned()];
    let sysadmin = ["sysadmin".to_owned()];
    let user = ["user".to_owned()];
    let teacher = ["teacher".to_owned()];
    assert!(!rbac::can_manage_role_set(false, false, &user, &teacher));
    assert!(rbac::can_manage_role_set(false, true, &user, &teacher));
    for protected in [&admin, &sysadmin] {
        assert!(!rbac::can_manage_role_set(false, true, &user, protected));
        assert!(!rbac::can_manage_role_set(false, true, protected, &user));
        assert!(rbac::can_manage_role_set(true, false, &user, protected));
        assert!(rbac::can_manage_role_set(true, false, protected, &user));
    }
}

#[test]
fn ip_strategy_batch_parser_requires_canonical_cidrs_and_removes_duplicates() {
    let parsed =
        parse_ip_batch(&[vec!["192.0.2.1".to_owned(), "192.0.2.1/32".to_owned()]]).unwrap();
    assert_eq!(parsed, vec![vec!["192.0.2.1/32".to_owned()]]);
    assert!(parse_ip_batch(&[vec!["192.0.2.1/24".to_owned()]]).is_err());
}

#[test]
fn whitelist_input_limit_precedes_deduplication_and_cidr_parsing() {
    use rhenium_user::ip_policy::parse_whitelist;
    let values: Vec<String> = (0..200).map(|index| format!("192.0.2.{index}")).collect();
    assert_eq!(parse_whitelist(&values).unwrap().len(), 200);
    assert_eq!(parse_ip_batch(&[values]).unwrap()[0].len(), 200);
    let duplicates = vec!["192.0.2.1".to_owned(); 200];
    assert_eq!(parse_whitelist(&duplicates).unwrap().len(), 1);
    let mut too_many = duplicates;
    too_many.push("invalid".to_owned());
    for error in [
        parse_whitelist(&too_many).unwrap_err(),
        parse_ip_batch(&[too_many]).unwrap_err(),
    ] {
        assert!(matches!(error, rhenium_core::AppError::Business {
            code: rhenium_core::ErrorCode::ValidationFailed, message, ..
        } if message == "IP 白名单条目不能超过 200 个"));
    }
}
