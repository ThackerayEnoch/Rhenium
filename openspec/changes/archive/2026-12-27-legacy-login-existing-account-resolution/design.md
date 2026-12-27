# Design

## Context

Role assignment locks the account row before updating role membership and advances the account's session epoch in that transaction. The login finalizer already takes the same account lock, reads role and permission snapshots, and checks the authoritative epoch after writing the session. The binding table uniquely identifies both the legacy identity and the target account without a foreign key.

## Decisions

- Use the existing left join for explicit binding lookup so the missing account in a dangling binding remains distinguishable from an absent binding. Check the normalized username next and apply a shared eligibility query for conflicts. Pass the verified legacy identity to the login finalizer only for a username match. An explicit binding or newly committed on-demand binding uses the ordinary finalizer.
- Run the same eligibility query again with the account row locked, before loading role and permission snapshots. Check the role code across all assignments and check any binding to a different identity. Role assignment serializes on this lock, and the existing epoch and revocation checks cover a promotion that follows the login transaction. Return the matching conflict reason and roll back before session issuance when the locked lookup rejects. Binding conflicts use the existing unique target key for their lookup. The online binding writer only binds the new account it inserts in the same transaction.
- Preserve the MySQL source, expiry calculation, account insert and savepoint retry. After rollback on a conflicting username or binding key, use the same explicit-binding and username resolution rules. Existing matched accounts receive no binding writes, preserving their eligibility for bulk migration preflight.

## Risks and verification

- The verified HUSTOJ identity can authenticate a same-name local account in the `user`, `teacher`, or `admin` role. Admission checks precede resolution, and PostgreSQL continues to decide account status, expiry, IP policy and session validity. Tests cover both enabled and disabled `sysadmin` bindings and explicitly bound administrators.
- Concurrent role or binding changes between username lookup and the session transaction can alter eligibility. Use tests that insert each disqualifying assignment before releasing the account lock and assert a conflict with zero issued sessions. Use concurrent login fixtures to verify idempotent creation and native-registration recovery.
- Exercise the API and session regressions using a disposable PostgreSQL 18.3 instance with TCP disabled and a private Unix socket. The verification tasks also cover contract generation, Rust checks and OpenSpec validation.

## Migration plan

Deploy the backend with its regenerated contracts. The existing schema is sufficient and the previous resolver can be restored by reverting the backend and generated contract changes. The existing `auth.policy.allow_legacy_login` switch can disable the endpoint.
