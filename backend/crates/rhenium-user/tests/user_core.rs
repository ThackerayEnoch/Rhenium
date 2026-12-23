use rhenium_auth::SessionConfig;
use rhenium_core::{AppError, ErrorCode, UserId, UtcDateTime};
use rhenium_user::auth::dto::LoginUserDto;
use rhenium_user::auth::{
    build_clear_session_cookie, build_session_cookie, normalize_and_validate_username, AuthPolicy,
};
use rhenium_user::ip_policy::*;
use rhenium_user::profile::dto::{PublicUserProfileDto, UpdateMyProfileRequest};
use rhenium_user::shared::{
    normalize_email, normalize_student_no, validate_nickname, RoleBadgeDto, UserProfileFields,
    UserStatsDto,
};
use std::net::IpAddr;

#[cfg(test)]
fn ip(raw: &str) -> IpAddr {
    raw.parse().unwrap()
}
#[cfg(test)]
fn now() -> UtcDateTime {
    UtcDateTime::from_unix_timestamp(1_000).unwrap()
}
fn strategy(mode: IpMode, scope: IpScope) -> UserIpStrategyRecord {
    UserIpStrategyRecord {
        ipv4_mode: mode,
        ipv6_mode: mode,
        ip_scope: scope,
        is_enabled: true,
        expire_at: None,
    }
}

#[test]
fn canonical_cidrs_cover_bare_addresses_networks_and_prefix_limits() {
    for (raw, normalized) in [
        ("192.168.1.5", "192.168.1.5/32"),
        ("2001:db8::1", "2001:db8::1/128"),
        ("0.0.0.0/0", "0.0.0.0/0"),
        ("::/0", "::/0"),
        ("192.168.1.0/24", "192.168.1.0/24"),
        ("2001:db8::/32", "2001:db8::/32"),
    ] {
        assert_eq!(
            IpCidr::parse_canonical(raw).unwrap().to_string(),
            normalized
        );
    }
    for invalid in [
        "192.168.1.5/24",
        "2001:db8::1/64",
        "1.2.3.4/33",
        "::/129",
        "::/-1",
        "::/256",
        "bad",
        "1.2.3.4/",
        "::/1/2",
        "1.2.3.4/0",
    ] {
        assert!(
            matches!(
                IpCidr::parse_canonical(invalid),
                Err(AppError::Business {
                    code: ErrorCode::ValidationFailed,
                    ..
                })
            ),
            "{invalid}"
        );
    }
    let v4 = IpCidr::parse_canonical("10.0.0.0/8").unwrap();
    assert!(v4.contains(ip("10.1.2.3")));
    assert!(!v4.contains(ip("11.1.2.3")));
    assert!(!v4.contains(ip("::1")));
    let v6 = IpCidr::parse_canonical("2001:db8::/32").unwrap();
    assert!(v6.contains(ip("2001:db8:abcd::1")));
    assert!(!v6.contains(ip("2001:db9::1")));
    assert!(!v6.contains(ip("10.0.0.1")));
    assert!(IpCidr::parse_canonical("::/0")
        .unwrap()
        .contains(ip("ffff::1")));
    assert!(IpCidr::parse_canonical("0.0.0.0/0")
        .unwrap()
        .contains(ip("255.255.255.255")));
}

#[test]
fn private_address_classifier_checks_all_required_ranges_and_boundaries() {
    for raw in [
        "127.1.2.3",
        "10.0.0.1",
        "172.16.0.1",
        "172.31.255.255",
        "192.168.1.1",
        "169.254.0.1",
        "100.64.0.0",
        "100.127.255.255",
        "::1",
        "fc00::1",
        "fdff::1",
        "fe80::1",
        "febf::1",
    ] {
        assert!(is_private_ip(ip(raw)), "{raw}");
    }
    for raw in [
        "8.8.8.8",
        "172.15.255.255",
        "172.32.0.0",
        "100.63.255.255",
        "100.128.0.0",
        "169.253.1.1",
        "192.169.0.1",
        "2001:db8::1",
        "fbff::1",
        "fe00::1",
        "fec0::1",
        "::",
    ] {
        assert!(!is_private_ip(ip(raw)), "{raw}");
    }
}

#[test]
fn live_policy_covers_scopes_family_modes_whitelist_and_denial_code() {
    for (raw, private) in [
        ("10.1.2.3", true),
        ("8.8.8.8", false),
        ("fd00::1", true),
        ("2001:db8::1", false),
    ] {
        for scope in [IpScope::All, IpScope::PrivateOnly, IpScope::PublicOnly] {
            for mode in [IpMode::AllowAll, IpMode::DenyAll, IpMode::Whitelist] {
                let strategy = strategy(mode, scope);
                let matches_scope =
                    scope == IpScope::All || (scope == IpScope::PrivateOnly) == private;
                let list = [IpCidr::parse_canonical(raw).unwrap()];
                let allowed = matches_scope && mode != IpMode::DenyAll;
                let result = evaluate_ip_login_policy(ip(raw), now(), Some(&strategy), &list);
                assert_eq!(result.is_ok(), allowed, "{raw} {scope:?} {mode:?}");
                if !allowed {
                    assert!(
                        matches!(result, Err(AppError::Business { code: ErrorCode::AuthIpBlocked, message, .. }) if message == "当前 IP 不在允许登录范围内")
                    );
                }
                if mode == IpMode::Whitelist {
                    assert!(
                        evaluate_ip_login_policy(ip(raw), now(), Some(&strategy), &[]).is_err()
                    );
                }
            }
        }
    }
    let mixed = UserIpStrategyRecord {
        ipv4_mode: IpMode::AllowAll,
        ipv6_mode: IpMode::DenyAll,
        ..strategy(IpMode::AllowAll, IpScope::All)
    };
    assert!(evaluate_ip_login_policy(ip("8.8.8.8"), now(), Some(&mixed), &[]).is_ok());
    assert!(evaluate_ip_login_policy(ip("2001:db8::1"), now(), Some(&mixed), &[]).is_err());
}

#[test]
fn disabled_absent_and_expired_strategies_allow_login_with_live_time() {
    let address = ip("8.8.8.8");
    assert!(evaluate_ip_login_policy(address, now(), None, &[]).is_ok());
    let mut policy = strategy(IpMode::DenyAll, IpScope::PrivateOnly);
    policy.is_enabled = false;
    assert!(evaluate_ip_login_policy(address, now(), Some(&policy), &[]).is_ok());
    policy.is_enabled = true;
    for expiry in [999, 1000, 1001] {
        policy.expire_at = Some(UtcDateTime::from_unix_timestamp(expiry).unwrap());
        assert_eq!(
            evaluate_ip_login_policy(address, now(), Some(&policy), &[]).is_ok(),
            expiry <= 1000
        );
    }
}

#[test]
fn usernames_normalize_and_reject_non_ascii_and_invalid_lengths() {
    assert_eq!(
        normalize_and_validate_username("  Ab_12 ").unwrap(),
        "ab_12"
    );
    assert!(normalize_and_validate_username(&"a".repeat(20)).is_ok());
    for raw in [
        "abc",
        "",
        "a-bc",
        "ab cd",
        "你好ab",
        "ab\ncd",
        &"a".repeat(21),
    ] {
        assert!(normalize_and_validate_username(raw).is_err(), "{raw}");
    }
}

#[test]
fn profile_requests_use_strict_whitelists_and_unicode_length_bounds() {
    for unknown in [
        serde_json::json!({"student_no":"x"}),
        serde_json::json!({"is_disabled":true}),
        serde_json::json!({"profile":{"email":"secret"}}),
    ] {
        assert!(serde_json::from_value::<UpdateMyProfileRequest>(unknown).is_err());
    }
    let fields = UserProfileFields {
        school: Some("中".repeat(64)),
        major: Some("a".repeat(64)),
        real_name: Some("名".repeat(32)),
        signature: Some("line\nline".to_owned()),
    };
    assert!(fields.validate().is_ok());
    for fields in [
        UserProfileFields {
            school: Some("中".repeat(65)),
            ..Default::default()
        },
        UserProfileFields {
            major: Some("a".repeat(65)),
            ..Default::default()
        },
        UserProfileFields {
            real_name: Some("a".repeat(33)),
            ..Default::default()
        },
        UserProfileFields {
            signature: Some("a".repeat(201)),
            ..Default::default()
        },
        UserProfileFields {
            school: Some("line\nline".to_owned()),
            ..Default::default()
        },
        UserProfileFields {
            signature: Some("a\tb".to_owned()),
            ..Default::default()
        },
    ] {
        assert!(fields.validate().is_err());
    }
    assert_eq!(validate_nickname("  昵称  ").unwrap(), "昵称");
    for nickname in ["", "a", "a\nb", &"名".repeat(33)] {
        assert!(validate_nickname(nickname).is_err());
    }
}

#[test]
fn optional_email_and_student_number_normalize_and_validate() {
    assert_eq!(
        normalize_email(" User@Example.COM ").unwrap().as_deref(),
        Some("user@example.com")
    );
    assert_eq!(normalize_email("  ").unwrap(), None);
    assert_eq!(normalize_student_no(" ").unwrap(), None);
    assert_eq!(
        normalize_student_no(" Ab-12_ ").unwrap().as_deref(),
        Some("Ab-12_")
    );
    for email in [
        "a@b",
        "@a.b",
        "a@.b",
        "a@b.",
        "a@b.c@d",
        "a b@c.d",
        "a\n@b.c",
        &format!("{}@a.b", "a".repeat(125)),
    ] {
        assert!(normalize_email(email).is_err(), "{email}");
    }
    for student in ["a b", "学号", "a!", &"a".repeat(33)] {
        assert!(normalize_student_no(student).is_err());
    }
    assert!(AuthPolicy::default().allow_register);
    assert!(!AuthPolicy::default().require_student_no);
}

#[test]
fn session_cookie_and_clear_cookie_preserve_secure_setting_and_ttl() {
    for secure in [false, true] {
        let config = SessionConfig {
            cookie_secure: secure,
            token_ttl_secs: 7200,
            ..Default::default()
        };
        let suffix = if secure { "; Secure" } else { "" };
        assert_eq!(
            build_session_cookie("token", config)
                .unwrap()
                .to_str()
                .unwrap(),
            format!("Authorization=token; HttpOnly; SameSite=Lax; Path=/; Max-Age=7200{suffix}")
        );
        assert_eq!(
            build_clear_session_cookie(config).to_str().unwrap(),
            format!("Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{suffix}")
        );
    }
    assert!(build_session_cookie("bad\r\nvalue", SessionConfig::default()).is_err());
}

#[test]
fn public_dtos_and_login_dto_serialize_without_private_fields_or_tokens() {
    let public = PublicUserProfileDto {
        id: UserId::new(1).unwrap(),
        username: "user".to_owned(),
        nickname: "昵称".to_owned(),
        email: Some("profile@example.test".to_owned()),
        avatar_url: None,
        profile: UserProfileFields::default(),
        roles: vec![RoleBadgeDto {
            code: "user".to_owned(),
            name: "User".to_owned(),
        }],
        stats: UserStatsDto {
            solved_count: 0,
            submission_count: 0,
            ac_count: 0,
            last_solved_at: None,
            rank: Some(1),
        },
        created_at: now(),
    };
    let mut value = serde_json::to_value(public).unwrap();
    assert_eq!(value["email"], "profile@example.test");
    for field in [
        "student_no",
        "is_disabled",
        "expire_at",
        "password_initialized",
        "password_hash",
    ] {
        assert!(value.get(field).is_none());
    }
    value.as_object_mut().unwrap().remove("email");
    let old_profile: PublicUserProfileDto = serde_json::from_value(value).unwrap();
    assert!(old_profile.email.is_none());
    let login = LoginUserDto {
        id: UserId::new(1).unwrap(),
        username: "user".to_owned(),
        nickname: "昵称".to_owned(),
        roles: vec![],
        perms: vec![],
        password_initialized: true,
        first_password_required: None,
    };
    let value = serde_json::to_value(login).unwrap();
    assert!(value.get("token").is_none());
    assert!(value.get("password_hash").is_none());
    assert!(value.get("first_password_required").is_none());
}
