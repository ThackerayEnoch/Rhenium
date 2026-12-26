use rhenium_auth::{perm, role, AuthSession, PasswordPolicyConfig};
use rhenium_core::UserId;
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

fn assignment_actor(user_id: UserId, roles: &[&str], has_permission: bool) -> AuthSession {
    AuthSession {
        user_id,
        username: "actor".into(),
        roles: roles.iter().map(|code| (*code).into()).collect(),
        perms: if has_permission {
            vec![perm::ROLE_ASSIGN.into()]
        } else {
            Vec::new()
        },
        login_ip: None,
        login_at: None,
    }
}

#[test]
fn role_assignment_checks_each_actor_role_against_current_and_requested_ranks() {
    let codes = [
        role::USER,
        role::COLLABORATOR,
        role::TEACHER,
        role::PROBLEM_EDITOR,
        role::ADMIN,
        role::SYSADMIN,
    ];
    let target = UserId::new(2).unwrap();
    for (actor_rank, actor_role) in codes.iter().enumerate() {
        let actor = assignment_actor(UserId::new(1).unwrap(), &[*actor_role], true);
        for (current_rank, current) in codes.iter().enumerate() {
            for (requested_rank, requested) in codes.iter().enumerate() {
                let expected = match actor_rank {
                    5 => true,
                    4 => current_rank.max(requested_rank) <= 3,
                    2 => {
                        (current_rank == requested_rank && current_rank <= 2)
                            || (current_rank == 2 && requested_rank == 0)
                    }
                    _ => false,
                };
                assert_eq!(
                    rbac::can_manage_role_set(
                        &actor,
                        target,
                        &[(*current).into()],
                        &[(*requested).into()]
                    ),
                    expected,
                    "{actor_role} changing {current} to {requested}"
                );
            }
        }
    }
}

#[test]
fn teacher_assignment_only_changes_teacher_membership_as_a_set() {
    let target = UserId::new(2).unwrap();
    for actor_roles in [
        vec![role::TEACHER],
        vec![role::TEACHER, role::COLLABORATOR],
        vec![role::TEACHER, role::PROBLEM_EDITOR],
    ] {
        let teacher = assignment_actor(UserId::new(1).unwrap(), &actor_roles, true);
        for (current, requested, expected) in [
            (vec!["user"], vec!["teacher", "user", "teacher"], true),
            (vec!["teacher", "user"], vec!["user", "teacher"], true),
            (vec!["teacher", "collaborator"], vec!["collaborator"], true),
            (vec!["teacher"], vec!["user"], true),
            (vec!["teacher"], vec![], false),
            (vec!["user"], vec!["teacher"], false),
            (vec!["user"], vec!["teacher", "collaborator"], false),
            (
                vec!["teacher", "collaborator"],
                vec!["collaborator", "user"],
                false,
            ),
            (
                vec!["user", "problem_editor"],
                vec!["user", "teacher"],
                false,
            ),
            (
                vec!["user", "unknown"],
                vec!["teacher", "user", "unknown"],
                false,
            ),
            (vec!["user"], vec!["user", "teacher", "unknown"], false),
        ] {
            let current: Vec<_> = current.into_iter().map(str::to_owned).collect();
            let requested: Vec<_> = requested.into_iter().map(str::to_owned).collect();
            assert_eq!(
                rbac::can_manage_role_set(&teacher, target, &current, &requested),
                expected,
                "{actor_roles:?} changing {current:?} to {requested:?}"
            );
            assert!(!rbac::can_manage_role_set(
                &teacher,
                teacher.user_id,
                &current,
                &requested
            ));
        }
    }
}

#[test]
fn assignment_requires_permission_and_prefers_privileged_roles_for_multi_role_actors() {
    let target = UserId::new(2).unwrap();
    let actor_id = UserId::new(1).unwrap();
    let user = [role::USER.into()];
    let editor = [role::PROBLEM_EDITOR.into()];
    let admin = [role::ADMIN.into()];
    for role_code in [role::TEACHER, role::ADMIN] {
        let without_permission = assignment_actor(actor_id, &[role_code], false);
        assert!(!rbac::can_manage_role_set(
            &without_permission,
            target,
            &user,
            &user
        ));
    }
    let elevated_teacher = assignment_actor(actor_id, &[role::TEACHER, role::ADMIN], true);
    assert!(rbac::can_manage_role_set(
        &elevated_teacher,
        target,
        &user,
        &editor
    ));
    assert!(!rbac::can_manage_role_set(
        &elevated_teacher,
        target,
        &admin,
        &user
    ));
    let sysadmin = assignment_actor(actor_id, &[role::TEACHER, role::SYSADMIN], false);
    assert!(rbac::can_manage_role_set(&sysadmin, target, &user, &admin));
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
