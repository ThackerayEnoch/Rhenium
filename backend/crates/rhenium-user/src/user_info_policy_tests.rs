use super::can_modify_user_info;
use rhenium_auth::role;
use rhenium_core::UserId;

#[test]
fn user_info_policy_checks_every_pair_of_role_ranks() {
    let roles = [
        role::USER,
        role::COLLABORATOR,
        role::TEACHER,
        role::PROBLEM_EDITOR,
        role::ADMIN,
        role::SYSADMIN,
    ];
    let actor = UserId::new(1).unwrap();
    let target = UserId::new(2).unwrap();
    for (actor_rank, actor_role) in roles.iter().enumerate() {
        for (target_rank, target_role) in roles.iter().enumerate() {
            let allowed = actor_rank >= target_rank
                && (*actor_role, *target_role) != (role::PROBLEM_EDITOR, role::TEACHER);
            assert_eq!(
                can_modify_user_info(
                    actor,
                    target,
                    &[(*actor_role).into()],
                    &[(*target_role).into()]
                ),
                allowed,
                "{actor_role} editing {target_role}"
            );
        }
    }
}

#[test]
fn user_info_policy_uses_all_target_roles_and_handles_editor_teacher_combinations() {
    let actor = UserId::new(1).unwrap();
    let target = UserId::new(2).unwrap();
    for (actor_roles, target_roles, self_edit, expected) in [
        (
            vec!["problem_editor"],
            vec!["user", "teacher"],
            false,
            false,
        ),
        (
            vec!["problem_editor"],
            vec!["problem_editor", "teacher"],
            false,
            false,
        ),
        (
            vec!["teacher"],
            vec!["user", "problem_editor"],
            false,
            false,
        ),
        (
            vec!["problem_editor"],
            vec!["problem_editor", "teacher"],
            true,
            true,
        ),
        (vec!["teacher"], vec!["user", "teacher"], true, true),
        (
            vec!["problem_editor", "teacher"],
            vec!["teacher"],
            false,
            true,
        ),
        (
            vec!["teacher", "problem_editor"],
            vec!["problem_editor"],
            false,
            true,
        ),
        (
            vec!["admin", "problem_editor"],
            vec!["teacher"],
            false,
            true,
        ),
        (
            vec!["admin", "teacher"],
            vec!["user", "sysadmin"],
            false,
            false,
        ),
        (
            vec!["sysadmin", "teacher"],
            vec!["problem_editor", "teacher"],
            false,
            true,
        ),
        (vec!["user"], vec!["unknown"], false, true),
    ] {
        let actor_roles: Vec<_> = actor_roles.into_iter().map(str::to_owned).collect();
        let target_roles: Vec<_> = target_roles.into_iter().map(str::to_owned).collect();
        let target = if self_edit { actor } else { target };
        assert_eq!(
            can_modify_user_info(actor, target, &actor_roles, &target_roles),
            expected,
            "{actor_roles:?} editing {target_roles:?}"
        );
    }
}
