# Tasks

## 1. Rank exclusion behavior

- [x] 1.1 Update the rank exclusion query to return contest collaborators and users with any enabled non-`user` role, keep adding the contest creator, and verify `cargo test -p rhenium-contest` from `backend/`.
- [x] 1.2 Preserve `hide_admin_in_rank = false` behavior and First Blood omission for every excluded user, and verify the scoreboard unit tests with `cargo test -p rhenium-contest` from `backend/`.

## 2. PostgreSQL integration coverage

- [x] 2.1 Add isolated rank integration coverage for enabled and disabled non-user roles, a user holding both `user` and an enabled non-user role, multiple role matches, creator and collaborator exclusions, First Blood, and `hide_admin_in_rank = false`; verify using the private-socket TCP-disabled temporary PostgreSQL command below.
- [x] 2.2 Confirm existing 5-second rank TTL (`CONTEST_RANK_TTL_MS = 5_000`) and `sysadmin_members` epoch wiring remain unchanged and fresh PostgreSQL queries reflect role enabled-state changes (live Redis TTL/epoch runtime verification was not executed because no local `redis-server` binary is installed; Owner explicitly accepted this runtime verification waiver in Item 75 event `e1512`).

Run ignored PostgreSQL integration tests only against a temporary cluster with TCP disabled and a private Unix socket. From `backend/`, use:

```bash
set -Eeuo pipefail
PG_TMP="$(mktemp -d)"
cleanup() {
  if [ -d "$PG_TMP/data" ]; then
    pg_ctl -D "$PG_TMP/data" -m fast -w stop >/dev/null 2>&1 || true
  fi
  rm -rf "$PG_TMP"
}
trap cleanup EXIT
mkdir "$PG_TMP/socket"
initdb -D "$PG_TMP/data" -U postgres -A trust
pg_ctl -D "$PG_TMP/data" -o "-c listen_addresses='' -k $PG_TMP/socket" -w start
createdb -h "$PG_TMP/socket" -U postgres rhenium_contest_test
DATABASE_URL="postgresql://postgres@localhost/rhenium_contest_test?host=$PG_TMP/socket" cargo test -p rhenium-contest -- --ignored
```

## 3. Verification

- [x] 3.1 Run `cargo fmt --check` from `backend/` and `cargo clippy -p rhenium-contest --all-targets -- -D warnings` from `backend/`; record any pre-existing baseline failures separately.
- [x] 3.2 Run `cargo test -p rhenium-contest` from `backend/` and the isolated ignored PostgreSQL integration command above; record environment and any tests that cannot run.
- [x] 3.3 Run `make openspec-check` and `git diff --check` from the repository root, then inspect the final diff and confirm the staging area is empty.
