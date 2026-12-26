# Design

## Context

The role grant seed is the fresh-database baseline. Existing users need a migration because upgraded databases retain the grants recorded at installation. Administrative user writes already serialize on the sysadmin role row and re-read actor authority inside the transaction. Rejudge loads metadata for deduplicated problem/contest/language tuples.

## Goals / Non-Goals

Extend the default matrix with precise session invalidation, constrain teacher writes, and preserve historical contest task preparation. Expose account edit eligibility in the admin user response and keep source-of-truth authorization in the write transaction. Contest display stays with the classic frontend work, using current statistics and clarification fields.

## Decisions

- Use explicit catalog permission codes so custom permissions cannot become new baseline grants through a broad exclusion predicate. Keep migration inserts and cache epoch writes in a single transaction. Deduplicate affected users across roles and append revocation rows using the epoch returned by the update.
- Apply role assignment after locking and re-reading enabled actor roles and permissions. Evaluate current target roles without filtering disabled bindings. Compare role sets for the teacher-specific rules and reject unknown role codes in that branch. Preserve admin/sysadmin priority for actors with multiple roles.
- Derive enabled badges, maximum rank, and caller-specific `can_update` from the same target bindings, with disabled bindings participating in the rank and authorization policy. Apply the same projection to list, creation, import, and update responses. PUT repeats the permission and role checks under its existing transaction locks. The projection describes role eligibility, while payload-dependent safeguards still apply at write time.
- Keep rejudge authorization and submission locking. Read contest overrides with a left join and fall back to problem limits. Validate metadata before testing testcase completeness and before allowing any persistent or queue changes.

## Risks / Trade-offs

Existing custom grants remain in place, so the exact baseline counts apply to fresh or previously uncustomized installations. Verify role tuples line by line and preserve pre-existing optional grants in the upgrade test. Shared authorization state and pending session revocations are verified inside a private PostgreSQL instance. Judge isolation and production release are outside this verification.

## Migration Plan

Apply 0015 through the ordered runner while old application writers are stopped, then start services with the matching policy. Keep the generated standalone initialization bundle in sync. Before a populated cutover, record the exact role-permission pairs absent from the database. If rollback is needed, use the recorded delta to remove only migration additions in a compensating transaction, re-advance affected epochs, append revocation records, and remove migration 15 from the ledger after compensation. Retain the original epoch and outbox history.
