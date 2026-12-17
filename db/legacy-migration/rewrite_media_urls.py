#!/usr/bin/env python3
"""Atomic, idempotent PostgreSQL media URL rewriter for Rhenium migration.

Rewrites legacy DOJ image URL prefixes to Rhenium API media paths:
  /api/p/problem/upload/  ->  /api/uploads/problem/
  /api/c/contest/upload/  ->  /api/uploads/contest/
  /api/u/issue/upload/    ->  /api/uploads/issue/

Supports:
  - --dry-run to preview matched row counts without modifying data
  - --legacy-origin (repeatable) to also strip old domain prefixes such as
    https://oj.example.com/api/p/problem/upload/... -> /api/uploads/problem/...
"""

from __future__ import annotations

import argparse
import os
import sys

try:
    import psycopg
except ImportError as exc:
    sys.exit(f"Missing dependency 'psycopg': {exc}. Run: pip install -r db/legacy-migration/requirements.txt")


BASE_REPLACEMENTS: tuple[tuple[str, str], ...] = (
    ("/api/p/problem/upload/", "/api/uploads/problem/"),
    ("/api/c/contest/upload/", "/api/uploads/contest/"),
    ("/api/u/issue/upload/", "/api/uploads/issue/"),
)

# (table, columns)
TARGETS: tuple[tuple[str, tuple[str, ...]], ...] = (
    ("problem", ("description", "input_desc", "output_desc", "hint")),
    ("contest", ("description",)),
    ("contest_notification", ("content",)),
    ("contest_clarification_message", ("content",)),
    ("notice", ("content",)),
    ("issue", ("description",)),
    ("issue_comment", ("content",)),
    ("user_account", ("avatar_url",)),
)


def build_replacements(legacy_origins: list[str]) -> list[tuple[str, str]]:
    pairs: list[tuple[str, str]] = []
    for origin in legacy_origins:
        clean_origin = origin.strip().rstrip("/")
        if not clean_origin:
            continue
        for old_path, new_path in BASE_REPLACEMENTS:
            pairs.append((f"{clean_origin}{old_path}", new_path))
    pairs.extend(BASE_REPLACEMENTS)
    return pairs


def build_replace_expr(col: str, replacements: list[tuple[str, str]], params: list[str]) -> str:
    expr = col
    for old_s, new_s in replacements:
        expr = f"replace({expr}, %s, %s)"
        params.append(old_s)
        params.append(new_s)
    return expr


def build_where_clause(columns: tuple[str, ...], replacements: list[tuple[str, str]], params: list[str]) -> str:
    conds: list[str] = []
    for col in columns:
        for old_s, _ in replacements:
            conds.append(f"{col} LIKE %s")
            params.append(f"%{old_s}%")
    return " OR ".join(conds)


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description="Rewrite legacy DOJ image URLs to Rhenium /api/uploads/ paths in PostgreSQL")
    p.add_argument(
        "--pg-dsn",
        default=os.getenv("PG_DSN", "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"),
        help="PostgreSQL connection URI",
    )
    p.add_argument(
        "--legacy-origin",
        action="append",
        default=[],
        metavar="ORIGIN",
        help="Optional legacy origin to strip, repeatable (e.g. --legacy-origin https://oj.example.com)",
    )
    p.add_argument("--dry-run", action="store_true", help="Count affected rows without updating")
    return p.parse_args()


def main() -> int:
    args = parse_args()
    replacements = build_replacements(args.legacy_origin)

    print(f"=== Rhenium Media URL Rewrite ({'DRY-RUN' if args.dry_run else 'APPLY'}) ===")
    for old_s, new_s in replacements:
        print(f"  {old_s}  ->  {new_s}")
    print()

    total_rows = 0
    with psycopg.connect(args.pg_dsn, autocommit=False) as conn:
        with conn.cursor() as cur:
            for table, cols in TARGETS:
                if args.dry_run:
                    params: list[str] = []
                    where_sql = build_where_clause(cols, replacements, params)
                    cur.execute(f"SELECT COUNT(*) FROM {table} WHERE {where_sql}", params)
                    affected = int(cur.fetchone()[0])
                else:
                    params = []
                    set_clauses = [f"{c} = {build_replace_expr(c, replacements, params)}" for c in cols]
                    where_sql = build_where_clause(cols, replacements, params)
                    cur.execute(f"UPDATE {table} SET {', '.join(set_clauses)} WHERE {where_sql}", params)
                    affected = cur.rowcount

                total_rows += affected
                print(f"  {table:<32} {affected:>8} row(s)")

        if args.dry_run:
            conn.rollback()
            print(f"\n[dry-run] Total matching rows: {total_rows} (no changes committed)")
        else:
            conn.commit()
            print(f"\nCommitted updates across {total_rows} row(s).")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
