#!/usr/bin/env bash

# Apply numbered SQL migrations through a psql command supplied by the caller.
# Usage: db_migrate_run MIGRATIONS_DIR psql-command... -- psql-arguments...
db_migrate_run() {
  local migration_dir="$1"
  shift
  local -a psql_command=()
  while (($#)) && [[ "$1" != -- ]]; do
    psql_command+=("$1")
    shift
  done
  [[ "${1:-}" == -- ]] || { printf 'db-migrate: missing -- before psql args\n' >&2; return 2; }
  shift
  psql_command+=("$@")

  local query result
  result="$(printf '%s\n' "SELECT to_regclass('public.schema_migrations') IS NOT NULL;" | "${psql_command[@]}" -v ON_ERROR_STOP=1 -tA)" || return $?
  if [[ "$result" == t ]]; then
    result="$(printf '%s\n' "SELECT COUNT(*) FROM public.schema_migrations;" | "${psql_command[@]}" -v ON_ERROR_STOP=1 -tA)" || return $?
  else
    result=0
  fi
  if [[ "$result" == 0 ]]; then
    local state
    state="$(printf '%s\n' "SELECT (SELECT COUNT(*) FROM unnest(ARRAY['user_account','role','problem','contest','submission','submission_case','user_statistics','system_config']) AS a(name) WHERE to_regclass('public.' || name) IS NOT NULL)::text || ':' || (SELECT COUNT(*) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN ('r','p') AND c.relname <> 'schema_migrations')::text || ':' || COALESCE((SELECT format('%s:%s:%s', data_type, is_nullable, column_default) FROM information_schema.columns WHERE table_schema='public' AND table_name='submission' AND column_name='judge_version'), 'absent');" | "${psql_command[@]}" -v ON_ERROR_STOP=1 -tA)" || return $?
    local anchors tables judge
    IFS=: read -r anchors tables judge <<< "$state"
    local adopt_baseline=0
    if [[ "$tables" == 0 ]]; then
      : # Empty database, numbered migrations start at 1.
    elif [[ "$anchors" == 8 && ( "$judge" == absent || "$judge" == 'bigint:NO:1' || "$judge" == 'bigint:NO:1::bigint' ) ]]; then
      adopt_baseline=1
    else
      printf 'db-migrate: refusing unknown or partial non-empty database (anchors=%s tables=%s judge_version=%s)\n' "$anchors" "$tables" "$judge" >&2
      return 1
    fi
    query="CREATE TABLE IF NOT EXISTS public.schema_migrations (version BIGINT PRIMARY KEY, filename TEXT NOT NULL, applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW());"
    printf '%s\n' "$query" | "${psql_command[@]}" -v ON_ERROR_STOP=1 || return $?
    if (( adopt_baseline )); then
      printf "INSERT INTO public.schema_migrations(version, filename) VALUES (1, '0001_init.sql');\n" | "${psql_command[@]}" -v ON_ERROR_STOP=1 || return $?
    fi
  fi
  if [[ "$result" != 0 ]]; then
    query="CREATE TABLE IF NOT EXISTS public.schema_migrations (version BIGINT PRIMARY KEY, filename TEXT NOT NULL, applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW());"
    printf '%s\n' "$query" | "${psql_command[@]}" -v ON_ERROR_STOP=1 || return $?
  fi

  local -a files=() versions=() names=()
  local file name prefix version i j tmp
  shopt -s nullglob
  files=("$migration_dir"/[0-9]*_*.sql)
  shopt -u nullglob
  for file in "${files[@]}"; do
    name="${file##*/}"
    prefix="${name%%_*}"
    [[ "$prefix" =~ ^[0-9]+$ ]] || { printf 'db-migrate: invalid migration prefix: %s\n' "$name" >&2; return 1; }
    versions+=("$((10#$prefix))")
    names+=("$name")
  done
  for ((i=0; i<${#versions[@]}; i++)); do
    for ((j=i+1; j<${#versions[@]}; j++)); do
      if (( versions[j] < versions[i] )); then
        tmp="${versions[i]}"; versions[i]="${versions[j]}"; versions[j]="$tmp"
        tmp="${names[i]}"; names[i]="${names[j]}"; names[j]="$tmp"
      fi
    done
  done
  for ((i=1; i<${#versions[@]}; i++)); do
    (( versions[i] != versions[i-1] )) || { printf 'db-migrate: duplicate migration version %s\n' "${versions[i]}" >&2; return 1; }
  done
  for ((i=0; i<${#versions[@]}; i++)); do
    version="${versions[i]}"; name="${names[i]}"
    result="$(printf 'SELECT 1 FROM public.schema_migrations WHERE version=%s;\n' "$version" | "${psql_command[@]}" -v ON_ERROR_STOP=1 -tA)" || return $?
    [[ "$result" == 1 ]] && continue
    {
      cat "$migration_dir/$name"
      printf "\nINSERT INTO public.schema_migrations(version, filename) VALUES (%s, '%s');\n" "$version" "$name"
    } | "${psql_command[@]}" -v ON_ERROR_STOP=1 -1 || return $?
  done
}
