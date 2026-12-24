#!/usr/bin/env bash
set -euo pipefail
repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
source "$repo/scripts/lib/db-migrate.sh"

# Keep the standalone legacy import compatible with SQL clients and the ordered migration runner.
emit_init() {
  cat <<'SQL'
-- Generated PostgreSQL initialization bundle for fresh Rhenium databases.
-- Regenerate from the repository root:
--   bash scripts/tests/system-config-migration.sh --emit-init > db/DB_init.sql
BEGIN;

CREATE TABLE public.schema_migrations (
    version BIGINT PRIMARY KEY,
    filename TEXT NOT NULL,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
SQL
  local file name prefix
  for file in "$repo"/db/migrations/[0-9][0-9][0-9][0-9]_*.sql; do
    name="${file##*/}"
    prefix="${name%%_*}"
    printf '\n-- %s\n' "$name"
    cat "$file"
    printf "\nINSERT INTO public.schema_migrations (version, filename) VALUES (%d, '%s');\n" "$((10#$prefix))" "$name"
  done
  printf '\n-- 001_init_rbac_languages.sql\n'
  cat "$repo/db/seed/001_init_rbac_languages.sql"
  printf '\nCOMMIT;\n'
}

if [[ "${1:-}" == --emit-init ]]; then
  emit_init
  exit
fi

: "${B4_CONFIG_TEST_PSQL_URL:?Pass the explicit PostgreSQL URL for the disposable test server}"
base_url="${B4_CONFIG_TEST_PSQL_URL%/*}"
prefix="rhenium_config_${RANDOM}_$$"
scratch="$(mktemp -d)"
psql_admin=(psql -X -v ON_ERROR_STOP=1 "$B4_CONFIG_TEST_PSQL_URL")
databases=()
cleanup() {
  local db
  for db in "${databases[@]}"; do
    "${psql_admin[@]}" -qc "DROP DATABASE \"$db\"" || true
  done
  rm -rf -- "$scratch"
}
trap cleanup EXIT

new_db() {
  local db="${prefix}_$1"
  "${psql_admin[@]}" -qc "CREATE DATABASE \"$db\""
  databases+=("$db")
  psql_db=(psql -X -v ON_ERROR_STOP=1 "$base_url/$db")
}
sql() { "${psql_db[@]}" -qtAc "$1"; }
apply() { db_migrate_run "$1" "${psql_db[@]}" -- >/dev/null; }
seed() { "${psql_db[@]}" -qf "$repo/db/seed/001_init_rbac_languages.sql" >/dev/null; }
assert_eq() {
  if [[ "$1" != "$2" ]]; then
    printf 'Expected <%s>, got <%s>\n' "$2" "$1" >&2
    return 1
  fi
}
assert_defaults() {
  assert_eq "$(sql "SELECT count(*) FROM system_config WHERE key IN ('site.basic','home.banners','auth.policy','site.features') AND revision=1")" 4
  assert_eq "$(sql "SELECT value = '{\"allow_avatar_upload\":true,\"allow_profile_update\":true,\"allow_submission\":true,\"allow_issue_feedback\":true}'::jsonb AND NOT is_public FROM system_config WHERE key='site.features'")" t
}

assert_epochs_and_binding_schema() {
  assert_eq "$(sql "SELECT scope || '=' || version FROM cache_epoch
                   WHERE scope IN ('config_public','languages_global') AND entity_id=0 ORDER BY scope")" \
    $'config_public=3\nlanguages_global=3'
  assert_eq "$(sql "SELECT value->>'allow_legacy_login' FROM system_config WHERE key='auth.policy'")" false
  assert_eq "$(sql "SELECT count(*) FROM pg_constraint WHERE contype='f' AND
                  'public.legacy_hustoj_user_binding'::regclass IN (conrelid, confrelid)")" 0
}

new_db fresh
apply "$repo/db/migrations"
assert_defaults
seed
seed
assert_defaults
assert_epochs_and_binding_schema
printf 'PASS ordered fresh initialization and repeated seeds\n'

new_db adopted
"${psql_db[@]}" -qf "$repo/db/migrations/0001_init.sql" >/dev/null
sql "INSERT INTO system_config(key,value,description,is_public,updated_by,updated_at)
     VALUES ('auth.policy','{\"allow_register\":false,\"require_student_no\":true}','legacy private',false,35,'2026-01-01 UTC'),
            ('home.banners','{\"items\":[{\"image_url\":\"/api/uploads/site/fixture.png\"}]}','legacy media',true,42,'2026-02-01 UTC'),
            ('unrelated.custom','{\"retained\":true}','custom',false,19,'2026-03-01 UTC')" >/dev/null
read_preserved="SELECT jsonb_agg(to_jsonb(c) - 'revision' ORDER BY key) FROM system_config c
                WHERE key IN ('auth.policy','home.banners','unrelated.custom')"
expected="$(sql "SELECT jsonb_agg(
                   CASE WHEN key='auth.policy' THEN
                         jsonb_set(to_jsonb(c) - 'revision', '{value}', value || '{\"allow_legacy_login\":false}'::jsonb)
                        ELSE to_jsonb(c) - 'revision' END ORDER BY key)
                  FROM system_config c WHERE key IN ('auth.policy','home.banners','unrelated.custom')")"
apply "$repo/db/migrations"
apply "$repo/db/migrations"
seed
assert_eq "$(sql "$read_preserved")" "$expected"
assert_eq "$(sql "SELECT count(*) FROM schema_migrations WHERE version IN (1, 9)")" 2
assert_eq "$(sql "SELECT count(*) FROM system_config WHERE revision=1")" 5
printf 'PASS adopted baseline, false flags, metadata, unrelated values and media preservation\n'

new_db seeded
for file in "$repo"/db/migrations/000[1-8]_*.sql; do cp "$file" "$scratch"; done
apply "$scratch"
seed
# Model the old seed by removing the row introduced with migration 0009.
sql "DELETE FROM system_config WHERE key='site.features';
     UPDATE system_config SET value='{\"allow_register\":false,\"require_student_no\":false}'
     WHERE key='auth.policy'" >/dev/null
apply "$repo/db/migrations"
seed
assert_defaults
assert_eq "$(sql "SELECT value->>'allow_register' FROM system_config WHERE key='auth.policy'")" false
printf 'PASS upgrade from a seeded numbered database without resetting its policies\n'

new_db collision
apply "$scratch"
for visibility in true false; do
  sql "INSERT INTO system_config(key,value,is_public) VALUES ('site.features','{\"existing\":true}',$visibility)
       ON CONFLICT (key) DO UPDATE SET is_public=EXCLUDED.is_public" >/dev/null
  prior="$(sql "SELECT to_jsonb(c) FROM system_config c WHERE key='site.features'")"
  if apply "$repo/db/migrations" 2>"$scratch/collision.log"; then
    printf 'Expected reserved key collision to reject migration\n' >&2
    exit 1
  fi
  grep -q 'site.features already exists' "$scratch/collision.log"
  assert_eq "$(sql "SELECT to_jsonb(c) FROM system_config c WHERE key='site.features'")" "$prior"
  assert_eq "$(sql 'SELECT count(*) FROM schema_migrations WHERE version=9')" 0
  assert_eq "$(sql "SELECT count(*) FROM information_schema.columns WHERE table_name='system_config' AND column_name='revision'")" 0
done
sql "UPDATE system_config SET key='legacy.site.features' WHERE key='site.features'" >/dev/null
apply "$repo/db/migrations"
assert_defaults
assert_eq "$(sql "SELECT value = '{\"existing\":true}'::jsonb AND NOT is_public FROM system_config WHERE key='legacy.site.features'")" t
printf 'PASS public/private collision rollback and explicit resolution\n'

new_db consolidated
emit_init > "$scratch/DB_init.sql"
cmp "$repo/db/DB_init.sql" "$scratch/DB_init.sql"
"${psql_db[@]}" -qf "$repo/db/DB_init.sql" >/dev/null
apply "$repo/db/migrations"
seed
assert_defaults
assert_epochs_and_binding_schema
printf 'PASS standalone DB_init generation and migration runner interoperability\n'

new_db schema
"${psql_db[@]}" -qf "$repo/db/schema.sql" >/dev/null
assert_defaults
assert_epochs_and_binding_schema
printf 'PASS fresh-DB epoch and binding schema parity across all three initialization paths\n'

migration="$repo/db/migrations/0013_add_allow_legacy_login_policy.sql"
apply_0013() { "${psql_db[@]}" -qf "$migration" >/dev/null; }
snapshot_policy="SELECT to_jsonb(c) || jsonb_build_object('xmin',xmin::text,'ctid',ctid::text)
                 FROM system_config c WHERE key='auth.policy'"
snapshot_epoch="SELECT to_jsonb(e) || jsonb_build_object('xmin',xmin::text,'ctid',ctid::text)
                FROM cache_epoch e WHERE scope='config_public' AND entity_id=0"

new_db replay
apply "$repo/db/migrations"
seed
for enabled in false true; do
  sql "UPDATE system_config SET value=jsonb_set(value,'{allow_legacy_login}',to_jsonb($enabled))
       WHERE key='auth.policy'" >/dev/null
  policy_before="$(sql "$snapshot_policy")"
  epoch_before="$(sql "$snapshot_epoch")"
  apply_0013
  assert_eq "$(sql "$snapshot_policy")" "$policy_before"
  assert_eq "$(sql "$snapshot_epoch")" "$epoch_before"
done
sql "UPDATE system_config SET value='[]' WHERE key='auth.policy'" >/dev/null
policy_before="$(sql "$snapshot_policy")"
epoch_before="$(sql "$snapshot_epoch")"
if apply_0013 2>"$scratch/auth-policy.log"; then
  printf 'Expected non-object auth.policy to reject migration\n' >&2
  exit 1
fi
grep -q 'auth.policy must be a JSON object' "$scratch/auth-policy.log"
assert_eq "$(sql "$snapshot_policy")" "$policy_before"
assert_eq "$(sql "$snapshot_epoch")" "$epoch_before"
printf 'PASS enabled policy preservation, zero-write replay, and non-object policy rejection\n'

new_db rollback
apply "$repo/db/migrations"
seed
sql "INSERT INTO user_account (id,username,nickname,password_hash)
     VALUES (101,'bound_local','Bound','fixture'), (102,'bare_legacy','Bare','fixture'),
            (103,'second_bound','Second','fixture');
     INSERT INTO user_role(user_id,role_id) SELECT id,(SELECT id FROM role WHERE code='user')
     FROM user_account;
     INSERT INTO legacy_hustoj_user_binding(legacy_user_id,user_id,bound_source,created_at)
     VALUES ('legacy_other',101,'mysql_on_demand','2025-03-01 UTC'),
            ('second_legacy',103,'ops_backfill','2025-05-01 UTC');
     UPDATE system_config SET value=jsonb_set(value,'{allow_legacy_login}','true')
     WHERE key='auth.policy'" >/dev/null
snapshot_bindings="SELECT jsonb_agg(to_jsonb(b) ORDER BY legacy_user_id) FROM legacy_hustoj_user_binding b"
snapshot_users="SELECT jsonb_agg(to_jsonb(u) ORDER BY id) FROM user_account u"
snapshot_roles="SELECT jsonb_agg(to_jsonb(r) ORDER BY user_id,role_id) FROM user_role r"
bindings_before="$(sql "$snapshot_bindings")"
users_before="$(sql "$snapshot_users")"
roles_before="$(sql "$snapshot_roles")"
sql "BEGIN;
     UPDATE system_config SET value=value-'allow_legacy_login', revision=revision+1
     WHERE key='auth.policy';
     UPDATE cache_epoch SET version=version+1,updated_at=NOW()
     WHERE scope='config_public' AND entity_id=0;
     DELETE FROM schema_migrations WHERE version=13;
     COMMIT;" >/dev/null
assert_eq "$(sql "SELECT value ? 'allow_legacy_login' FROM system_config WHERE key='auth.policy'")" f
assert_eq "$(sql "$snapshot_bindings")" "$bindings_before"
apply "$repo/db/migrations"
assert_eq "$(sql "$snapshot_bindings")" "$bindings_before"
assert_eq "$(sql "$snapshot_users")" "$users_before"
assert_eq "$(sql "$snapshot_roles")" "$roles_before"
assert_eq "$(sql "SELECT value->>'allow_legacy_login' FROM system_config WHERE key='auth.policy'")" false
assert_eq "$(sql "SELECT version FROM cache_epoch WHERE scope='config_public' AND entity_id=0")" 5
assert_eq "$(sql "SELECT count(*) FROM schema_migrations WHERE version=13")" 1
printf 'PASS reversible rollback and re-upgrade with existing bindings and an unbound local account\n'
