#!/usr/bin/env bash
set -euo pipefail
ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
source "$ROOT_DIR/scripts/lib/db-migrate.sh"
container="rhenium-migration-test-${RANDOM}-$$"
tmp_dir="$(mktemp -d)"
cleanup() {
  docker rm -f "$container" >/dev/null 2>&1 || true
  rm -rf "$tmp_dir"
}
trap cleanup EXIT
if ! docker run --detach --name "$container" -e POSTGRES_PASSWORD=test_pass -e POSTGRES_DB=rhenium postgres:16-alpine >/dev/null; then
  printf 'Unable to start isolated postgres:16-alpine container %s\n' "$container" >&2
  exit 1
fi
psql=(docker exec -i "$container" psql -v ON_ERROR_STOP=1 -U postgres -d rhenium)
postgres_ready=0
for _ in {1..60}; do
  if docker exec "$container" pg_isready -U postgres -d rhenium >/dev/null 2>&1; then
    postgres_ready=1
    break
  fi
  sleep 1
done
if (( postgres_ready == 0 )); then
  docker exec "$container" pg_isready -U postgres -d rhenium
  exit 1
fi

query() { printf '%s\n' "$1" | "${psql[@]}" -tA; }
reset_db() { printf 'DROP EXTENSION IF EXISTS pg_trgm CASCADE; DROP SCHEMA public CASCADE; CREATE SCHEMA public;' | "${psql[@]}" >/dev/null; }
assert_eq() { [[ "$1" == "$2" ]] || { printf 'Assertion failed: expected <%s>, got <%s>\n' "$2" "$1" >&2; return 1; }; }

db_migrate_run "$ROOT_DIR/db/migrations" "${psql[@]}" --
assert_eq "$(query "SELECT string_agg(version::text, ',' ORDER BY version) FROM schema_migrations;")" '1,2'
assert_eq "$(query "SELECT data_type || ':' || is_nullable || ':' || column_default FROM information_schema.columns WHERE table_name='submission' AND column_name='judge_version';")" 'bigint:NO:1'
printf 'PASS empty database applies versions 1 and 2 in order\n'

reset_db
"${psql[@]}" < "$ROOT_DIR/db/migrations/0001_init.sql" >/dev/null
"${psql[@]}" -c "INSERT INTO submission (user_id, problem_id, language_id, code, client_ip, status) VALUES (1, 1, 1, 'fn main() {}', '127.0.0.1', 0);" >/dev/null
db_migrate_run "$ROOT_DIR/db/migrations" "${psql[@]}" --
assert_eq "$(query 'SELECT count(*) FROM submission;')" '1'
assert_eq "$(query 'SELECT judge_version FROM submission LIMIT 1;')" '1'
assert_eq "$(query 'SELECT filename FROM schema_migrations WHERE version=1;')" '0001_init.sql'
printf 'PASS legacy baseline adopted with submission preserved\n'

db_migrate_run "$ROOT_DIR/db/migrations" "${psql[@]}" --
assert_eq "$(query 'SELECT count(*) FROM schema_migrations;')" '2'
assert_eq "$(query 'SELECT count(*) FROM submission;')" '1'
printf 'PASS repeat run is idempotent\n'

reset_db
"${psql[@]}" -c 'CREATE TABLE unrelated(id integer);' >/dev/null
if db_migrate_run "$ROOT_DIR/db/migrations" "${psql[@]}" --; then
  printf 'Expected unknown database to be rejected\n' >&2; exit 1
fi
ledger_table_absent="$(query "SELECT to_regclass('public.schema_migrations') IS NULL;")"
assert_eq "$ledger_table_absent" 't'
printf 'PASS unknown partial database rejected without ledger\n'

reset_db
cp "$ROOT_DIR"/db/migrations/[0-9]*_*.sql "$tmp_dir/"
printf 'CREATE TABLE migration_rollback_probe(id integer);\nSELECT 1/0;\n' > "$tmp_dir/0003_failure.sql"
if db_migrate_run "$tmp_dir" "${psql[@]}" --; then
  printf 'Expected failing migration to fail\n' >&2; exit 1
fi
assert_eq "$(query 'SELECT count(*) FROM schema_migrations WHERE version=3;')" '0'
rollback_table_absent="$(query "SELECT to_regclass('public.migration_rollback_probe') IS NULL;")"
assert_eq "$rollback_table_absent" 't'
printf 'PASS failing migration rolls back SQL and ledger\n'
