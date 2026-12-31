# Design

## Context

See `proposal.md` for motivation and `specs/contest-rank-and-clarifications/spec.md` for the observable contract. The rank loader currently constructs one exclusion set only when `hide_admin_in_rank` is true. Its query includes contest collaborators and role members with `r.code = sysadmin`, then it adds `access.creator_id`. `compute_acm_scoreboard` consumes that set for both row omission and First Blood attribution. Rank snapshots have a 5,000 ms TTL and are versioned by `contest_rank` and `sysadmin_members` epochs.

The role filter is an authorization-adjacent display rule. Role membership changes for sysadmin already advance `sysadmin_members` and contest rank epochs. General role assignment changes advance per-user authorization/session epochs but do not advance this rank cache's role epoch. The five-second snapshot lifetime therefore bounds stale rank visibility for other role changes unless an existing sysadmin-membership invalidation also occurs.

## Goals / Non-Goals

**Goals:**

- Make the hidden-user set include any user with at least one enabled non-`user` role while preserving creator and collaborator exclusions.
- Keep that set as the source for scoreboard omission and First Blood attribution.
- Verify SQL behavior and cache-window behavior with isolated PostgreSQL integration coverage.

**Non-Goals:**

- Changing role assignment or role enabled-state mutation behavior, cache epoch policy, cache TTL, admin statistics, or scoreboard API shape.
- Changing the meaning of `hide_admin_in_rank = false`.
- Editing frontend files.

## Decisions

### Use a set-union SQL exclusion query

When `access.hide_admin_in_rank` is true, load the union of contest collaborator IDs and role-assigned user IDs using the following role predicate:

```sql
SELECT user_id FROM contest_collaborator WHERE contest_id = $1
UNION
SELECT ur.user_id
FROM user_role ur
JOIN role r ON r.id = ur.role_id
WHERE r.code <> 'user' AND r.is_enabled = TRUE
```

Keep `access.creator_id` in the same in-memory exclusion set. `UNION` deduplicates users who match multiple sources or multiple role rows. The enabled predicate means a disabled non-user role alone does not hide its holder. A user assigned both `user` and an enabled non-user role is hidden because the role query returns that user's ID. The non-user code predicate covers current staff roles and future role codes without maintaining an enumerated list.

When `hide_admin_in_rank` is false, do not load or apply the exclusion query. The creator, collaborators, and role holders retain their existing participation-based scoreboard visibility in that mode.

### Keep First Blood and admin statistics behavior aligned with existing ownership

Continue passing the full exclusion set into `compute_acm_scoreboard`, which omits hidden rows before public First Blood attribution. Admin contest statistics use their existing independent aggregation path and remain unchanged, including their existing eligible-user scope.

### Keep cache invalidation scope unchanged

Retain the 5-second contest rank TTL and existing epoch tuple in this focused behavior change. Sysadmin membership changes already invalidate rank via the `sysadmin_members` and contest-rank epochs. Other role assignment or role enabled-state updates may leave an old snapshot visible until its TTL expires, so integration coverage should account for the maximum five-second refresh window. If product requirements later require immediate hiding for all role changes, that needs a separate cache-invalidation change covering the role mutation owners and shared epoch policy.

### Use isolated PostgreSQL integration tests

Exercise the SQL-backed rank behavior against a temporary PostgreSQL cluster started with TCP listening disabled and a private Unix socket directory. Run the ignored `rhenium-contest` integration tests with `DATABASE_URL` pointing only to that temporary cluster. The test plan must not connect to a host-managed, shared, or production PostgreSQL instance.

## Risks / Trade-offs

- [Risk] Role changes outside sysadmin membership can be reflected by a cached rank snapshot for up to the 5-second TTL. → Document and verify this existing cache bound; leave broader epoch invalidation outside this change.
- [Risk] A role row with an unexpected code could be omitted incorrectly if the filter were hard-coded to current staff names. → Use the `r.code <> 'user'` predicate and test a representative additional non-user code.
- [Risk] Integration tests could accidentally use an ambient database URL. → Start a private-socket, TCP-disabled temporary cluster and set `DATABASE_URL` explicitly within the test command.

## Migration Plan

No schema migration is required. Deploy the backend implementation with the existing rank cache contract. Rolling back the backend change restores the current sysadmin-only role exclusion; cached entries naturally expire within the existing TTL.
