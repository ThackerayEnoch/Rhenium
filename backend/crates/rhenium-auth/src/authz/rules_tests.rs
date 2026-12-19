use super::*;
use rhenium_core::UserId;

#[test]
fn contest_admin_read_write_and_upload_apply_distinct_baseline_permissions() {
    let mut actor = AuthSession {
        user_id: UserId::new(1).unwrap(),
        username: "staff".to_owned(),
        roles: vec![],
        perms: vec![perm::CONTEST_VIEW_ALL.to_owned()],
        login_ip: None,
        login_at: None,
    };
    let evaluate = |actor: &AuthSession, policy| {
        AuthzPolicyId::Composite(policy)
            .evaluate(actor)
            .into_result()
    };
    assert!(evaluate(&actor, CompositePolicy::ContestAdminRead).is_ok());
    for policy in [
        CompositePolicy::ContestAdminWrite,
        CompositePolicy::ContestUpload,
        CompositePolicy::ProblemUpload,
        CompositePolicy::SiteUpload,
    ] {
        assert!(matches!(
            evaluate(&actor, policy),
            Err(AppError::Business {
                code: ErrorCode::PermForbidden,
                ..
            })
        ));
    }
    actor.perms = vec![perm::CONTEST_UPDATE_ALL.to_owned()];
    assert!(evaluate(&actor, CompositePolicy::ContestAdminWrite).is_ok());
    assert!(evaluate(&actor, CompositePolicy::ContestUpload).is_ok());
    assert!(AuthzPolicyId::Exact(perm::CONTEST_UPDATE)
        .evaluate(&actor)
        .into_result()
        .is_err());
    assert!(AuthzPolicyId::Prefix(perm::CONTEST_UPDATE)
        .evaluate(&actor)
        .into_result()
        .is_ok());
}

#[test]
fn clarification_and_submit_policies_follow_baseline_across_contest_phases() {
    use rhenium_core::UtcDateTime;
    use ContestPolicy::*;

    let actor = AuthSession {
        user_id: UserId::new(1).unwrap(),
        username: "participant".to_owned(),
        roles: vec![],
        perms: vec![],
        login_ip: None,
        login_at: None,
    };
    let contest = ContestAuthzFacts {
        creator_id: UserId::new(2).unwrap(),
        access_mode: "public".into(),
        is_visible: true,
        start_time: UtcDateTime::from_unix_timestamp(100).unwrap(),
        end_time: UtcDateTime::from_unix_timestamp(200).unwrap(),
        hide_admin_in_rank: false,
        open_case_result: false,
        code_share: false,
        enrolled: true,
        collaborator: false,
    };
    let (before, running, ended) = (99_000, 100_000, 200_000);
    let cases = [
        (
            ClarificationList,
            before,
            Some(ErrorCode::ContestNotStarted),
        ),
        (ClarificationList, running, None),
        (ClarificationList, ended, None),
        (
            ClarificationCreate,
            before,
            Some(ErrorCode::ContestNotStarted),
        ),
        (ClarificationCreate, running, None),
        (ClarificationCreate, ended, Some(ErrorCode::ContestEnded)),
        (Submit, before, Some(ErrorCode::ContestNotStarted)),
        (Submit, running, None),
        (Submit, ended, Some(ErrorCode::ContestEnded)),
        (
            StaffView,
            running,
            Some(ErrorCode::PermResourceOwnershipRequired),
        ),
    ];
    for (policy, at, expected) in cases {
        let actual = evaluate_contest(&actor, contest.clone(), policy, at);
        match (expected, actual) {
            (None, Ok(_)) => {}
            (Some(expected), Err(AppError::Business { code, .. })) => assert_eq!(code, expected),
            (expected, actual) => panic!("Expected {expected:?}, got {actual:?}"),
        }
    }
    let staff = ContestAuthzFacts {
        collaborator: true,
        enrolled: false,
        ..contest
    };
    assert!(evaluate_contest(&actor, staff.clone(), Submit, before).is_ok());
    assert!(evaluate_contest(&actor, staff.clone(), ClarificationReply, ended).is_ok());
    assert!(evaluate_contest(&actor, staff.clone(), StaffManage, before).is_ok());
    assert!(matches!(
        evaluate_contest(&actor, staff, StaffFull, before),
        Err(AppError::Business {
            code: ErrorCode::PermResourceOwnershipRequired,
            ..
        })
    ));
}
