#!/usr/bin/env python3
"""Repair legacy language splits offline after 0010. Keep the undo manifest with the backup."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import tempfile
from collections import defaultdict
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path

from migrate_mysql_to_pg import (
    DEFAULT_LANG_NAME_ALIASES,
    MysqlConfig,
    clean_dt,
    clean_str,
    clean_trimmed,
    normalize_lang_key,
    normalize_spj_language,
    open_mysql,
    parse_tz_offset,
    psycopg,
    require_canonical_languages,
)
from psycopg import sql


MERGED = {
    "C++ 17": {"C++ 11", "C++ 11 With O2"},
    "C 11": {"C 11 With O2"},
}
SPJ_RESTORATIONS = {
    "C++ 17": {"C++ 11", "C++ 11 With O2", "C++ 17 With O2"},
    "C++ 20": {"C++ 20 With O2"},
}
BATCH_SIZE = 500

SUBMISSION = "SELECT id, problem_id, user_id, code, language_id, judge_version FROM submission"
ENTITIES = {
    "problem": "SELECT id, display_id, title, spj_language, judge_version FROM problem",
    "contest": "SELECT id, title FROM contest",
}
SOURCE_ENTITIES = {
    "problem": "SELECT id, display_id, title, spj_language FROM `problem` WHERE id IN ({})",
    "contest": "SELECT id, title FROM `contest` WHERE id IN ({})",
}
SOURCE_LINKS = {
    "problem": """SELECT link.pid, l.id, l.name, l.oj, link.create_time
                  FROM `problem_language` link LEFT JOIN `language` l ON l.id = link.lid
                  WHERE link.pid IN ({}) ORDER BY link.id""",
    "contest": """SELECT link.contest_id, l.id, l.name, l.oj, link.create_time
                  FROM `contest_language` link LEFT JOIN `language` l ON l.id = link.language_id
                  WHERE link.contest_id IN ({}) ORDER BY link.id""",
}


@dataclass
class Report:
    missing_source: list[dict] = field(default_factory=list)
    ambiguous: list[dict] = field(default_factory=list)

    def add(self, category, table, row_id, reason):
        getattr(self, category).append({"table": table, "id": row_id, "reason": reason})


@dataclass
class Change:
    table: str
    id: int
    identity: dict
    version: int | None
    before: dict
    after: dict


def code_digest(code):
    return hashlib.sha256((clean_str(code) or "").encode("utf-8")).hexdigest()


def verified_source(rows, report, table, row_id):
    if len(rows) == 1 and rows[0][0] == row_id:
        return rows[0]
    if not rows:
        report.add("missing_source", table, row_id, "legacy ID absent")
    else:
        report.add("ambiguous", table, row_id, "legacy ID not unique or mismatched")
    return None


def submission_state(row):
    _, problem_id, user_id, code, language_id, version = row
    return {"problem_id": problem_id, "user_id": user_id, "code_sha256": code_digest(code)}, version, {
        "language_id": language_id,
    }


def plan_submission(row, source_rows, canonical, report):
    row_id = row[0]
    source = verified_source(source_rows, report, "submission", row_id)
    if source is None:
        return None
    identity, version, before = submission_state(row)
    if (source[1], source[2], code_digest(source[3])) != (
        identity["problem_id"], identity["user_id"], identity["code_sha256"],
    ):
        report.add("ambiguous", "submission", row_id, "problem, user or source code differs")
        return None
    wanted = DEFAULT_LANG_NAME_ALIASES.get(normalize_lang_key(clean_trimmed(source[4]) or "Unknown"))
    current = before["language_id"]
    if wanted is not None and canonical[wanted] == current:
        return None
    for old_name, split_names in MERGED.items():
        if current == canonical[old_name] and wanted in split_names:
            return Change("submission", row_id, identity, version, before, {"language_id": canonical[wanted]})
    report.add("ambiguous", "submission", row_id, "legacy language does not explain the merged target ID")
    return None


def owner_state(table, row, links):
    data = {"links": {str(key): stamp for key, stamp in sorted(links.items())}}
    if table == "problem":
        _, display_id, title, checker, version = row
        data["spj_language"] = checker
        return {"display_id": display_id, "title": title}, version, data
    return {"title": row[1]}, None, data


def plan_owner(table, row, source_rows, current_links, source_links, canonical, report):
    row_id = row[0]
    source = verified_source(source_rows, report, table, row_id)
    if source is None or source_links is None:
        return None
    identity, version, before = owner_state(table, row, current_links)
    source_title = clean_trimmed(source[2] if table == "problem" else source[1])
    title_matches = source_title is not None and source_title[:128] == identity["title"]
    source_display = clean_trimmed(source[1]) if table == "problem" else None
    display_matches = source_display is not None and source_display[:32] == identity.get("display_id")
    if not (title_matches or display_matches):
        report.add("ambiguous", table, row_id, "legacy display ID or title does not match")
        return None

    desired_links = current_links.copy()
    for old_name, split_names in MERGED.items():
        old_id = canonical[old_name]
        family = split_names | {old_name}
        before_ids = current_links.keys() & {canonical[name] for name in family}
        wanted_ids = {canonical[name] for name in source_links.keys() & family}
        if before_ids == wanted_ids:
            continue
        if not wanted_ids:
            report.add("missing_source", table, row_id, f"no legacy whitelist entry for {old_name}")
            return None
        if before_ids != {old_id}:
            report.add("ambiguous", table, row_id, f"target whitelist is not the original {old_name} merge")
            return None
        if old_id not in wanted_ids:
            del desired_links[old_id]
        elif source_links[old_name] is not None:
            desired_links[old_id] = source_links[old_name]
        for name in source_links.keys() & split_names:
            desired_links[canonical[name]] = source_links[name] or current_links[old_id]

    _, _, after = owner_state(table, row, desired_links)
    old_checker = before.get("spj_language")
    if old_checker in SPJ_RESTORATIONS:
        checker, _ = normalize_spj_language(source[3])
        if checker in SPJ_RESTORATIONS[old_checker]:
            after["spj_language"] = checker
        elif checker is None:
            report.add("missing_source", table, row_id, "legacy SPJ language absent")
            return None
        elif checker != old_checker:
            report.add("ambiguous", table, row_id, f"legacy SPJ language does not explain {old_checker}")
            return None
    if before == after:
        return None
    return Change(table, row_id, identity, version, before, after)


def read_source(my, statement, ids):
    grouped = defaultdict(list)
    with my.cursor() as cursor:
        cursor.execute(statement.format(", ".join(["%s"] * len(ids))), ids)
        for row in cursor.fetchall():
            grouped[row[0]].append(row)
    return grouped


def source_links(rows, src_tz, report, table, row_id):
    mapped = {}
    for _, language_id, name, oj, created_at in rows:
        if language_id is None:
            report.add("missing_source", table, row_id, "legacy whitelist language ID absent")
            return None
        if (clean_trimmed(oj) or "ME").upper() != "ME":
            continue
        canonical = DEFAULT_LANG_NAME_ALIASES.get(normalize_lang_key(clean_trimmed(name) or "Unknown"))
        if canonical is None:
            report.add("ambiguous", table, row_id, "unrecognized legacy whitelist language")
            return None
        stamp = clean_dt(created_at, src_tz)
        mapped.setdefault(canonical, encode_timestamp(stamp) if stamp is not None else None)
    return mapped


def encode_timestamp(stamp):
    return stamp.astimezone(timezone.utc).isoformat()


def read_links(pg, table, ids):
    links = defaultdict(dict)
    owner_id = sql.Identifier(f"{table}_id")
    link_table = sql.Identifier(f"{table}_language")
    query = sql.SQL("SELECT {id}, language_id, created_at FROM {table} WHERE {id} = ANY(%s)")
    for row_id, language_id, stamp in pg.execute(query.format(id=owner_id, table=link_table), (ids,)):
        links[row_id][language_id] = encode_timestamp(stamp)
    return links


def batches(pg, select, predicate, *predicate_params):
    last_id = 0
    while True:
        rows = pg.execute(
            f"{select} WHERE id > %s AND ({predicate}) ORDER BY id LIMIT %s",
            (last_id, *predicate_params, BATCH_SIZE),
        ).fetchall()
        if not rows:
            return
        yield rows
        last_id = rows[-1][0]


def plan_repairs(pg, my, canonical, src_tz, report):
    merged_ids = [canonical[name] for name in MERGED]
    for rows in batches(pg, SUBMISSION, "language_id = ANY(%s)", merged_ids):
        sources = read_source(
            my, "SELECT submit_id, p_id, u_id, code, language FROM `judge` WHERE submit_id IN ({})",
            [row[0] for row in rows],
        )
        for row in rows:
            change = plan_submission(row, sources[row[0]], canonical, report)
            if change is not None:
                yield change
    for table, select in ENTITIES.items():
        predicate = f"""EXISTS (SELECT 1 FROM {table}_language l
                              WHERE l.{table}_id = {table}.id AND l.language_id = ANY(%s))"""
        params = (merged_ids,)
        if table == "problem":
            predicate += " OR spj_language = ANY(%s)"
            params += (list(SPJ_RESTORATIONS),)
        for rows in batches(pg, select, predicate, *params):
            ids = [row[0] for row in rows]
            sources = read_source(my, SOURCE_ENTITIES[table], ids)
            source_associations = read_source(my, SOURCE_LINKS[table], ids)
            links = read_links(pg, table, ids)
            for row in rows:
                row_id = row[0]
                desired = source_links(source_associations[row_id], src_tz, report, table, row_id)
                change = plan_owner(table, row, sources[row_id], links[row_id], desired, canonical, report)
                if change is not None:
                    yield change


def write_change(pg, change, rollback=False):
    before, after = (change.after, change.before) if rollback else (change.before, change.after)
    if change.table == "submission":
        pg.execute("UPDATE submission SET language_id = %s, judge_version = judge_version + 1 WHERE id = %s",
                   (after["language_id"], change.id))
        return

    owner_id = sql.Identifier(f"{change.table}_id")
    link_table = sql.Identifier(f"{change.table}_language")
    removed = [int(key) for key in before["links"].keys() - after["links"].keys()]
    if removed:
        pg.execute(sql.SQL("DELETE FROM {} WHERE {} = %s AND language_id = ANY(%s)").format(link_table, owner_id),
                   (change.id, removed))
    added = after["links"].keys() - before["links"].keys()
    retained = {
        key for key in before["links"].keys() & after["links"].keys()
        if before["links"][key] != after["links"][key]
    }
    with pg.cursor() as cursor:
        if added:
            cursor.executemany(
                sql.SQL("INSERT INTO {} ({}, language_id, created_at) VALUES (%s, %s, %s)").format(link_table, owner_id),
                [(change.id, int(key), datetime.fromisoformat(after["links"][key])) for key in sorted(added)],
            )
        if retained:
            cursor.executemany(
                sql.SQL("UPDATE {} SET created_at = %s WHERE {} = %s AND language_id = %s").format(link_table, owner_id),
                [(datetime.fromisoformat(after["links"][key]), change.id, int(key)) for key in sorted(retained)],
            )
    if change.table == "problem":
        pg.execute("UPDATE problem SET spj_language = %s, judge_version = judge_version + 1 WHERE id = %s",
                   (after["spj_language"], change.id))
    pg.execute(
        """INSERT INTO cache_epoch (scope, entity_id) VALUES (%s, %s)
           ON CONFLICT (scope, entity_id) DO UPDATE
           SET version = cache_epoch.version + 1, updated_at = NOW()""",
        (f"{change.table}_detail", change.id),
    )


def database_identity(pg):
    return list(pg.execute("SELECT datname, oid FROM pg_database WHERE datname = current_database()").fetchone())


def rollback_manifest(pg, manifest, canonical):
    if (manifest["format"] != 1 or manifest["database"] != database_identity(pg)
            or manifest["canonical_languages"] != canonical):
        raise RuntimeError("Rollback manifest format, database, or language IDs do not match")
    count = 0
    seen = set()
    for raw in manifest["changes"]:
        change = Change(**raw)
        key = (change.table, change.id)
        if key in seen or change.before == change.after:
            raise RuntimeError(f"Invalid rollback change: {key}")
        seen.add(key)
        query = SUBMISSION if change.table == "submission" else ENTITIES[change.table]
        row = pg.execute(query + " WHERE id = %s", (change.id,)).fetchone()
        if row is None:
            raise RuntimeError(f"Rollback target disappeared: {key}")
        if change.table == "submission":
            identity, version, value = submission_state(row)
        else:
            current_links = read_links(pg, change.table, [change.id])
            identity, version, value = owner_state(change.table, row, current_links[change.id])
        if identity != change.identity:
            raise RuntimeError(f"Rollback target identity changed: {key}")
        if value == change.before and (version is None or version in (change.version, change.version + 2)):
            continue
        if value != change.after or (version is not None and version != change.version + 1):
            raise RuntimeError(f"Rollback target changed after repair: {key}")
        write_change(pg, change, rollback=True)
        count += 1
    return count


def save_manifest(path, manifest):
    # Publish the undo record before committing. A retry can recognize a transaction that never committed.
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False, encoding="utf-8", mode="w") as output:
        pending = Path(output.name)
        try:
            json.dump(manifest, output, indent=2)
            output.write("\n")
            output.flush()
            os.fsync(output.fileno())
            os.link(pending, path)
            descriptor = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(descriptor)
            finally:
                os.close(descriptor)
        finally:
            pending.unlink()


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dry-run", action="store_true")
    mode.add_argument("--apply", action="store_true")
    mode.add_argument("--rollback", type=Path, metavar="MANIFEST")
    parser.add_argument("--manifest-out", type=Path)
    parser.add_argument("--pg-dsn", default=os.getenv("PG_DSN"), required=not os.getenv("PG_DSN"))
    parser.add_argument("--mysql-host", default=os.getenv("MYSQL_HOST", "127.0.0.1"))
    parser.add_argument("--mysql-port", type=int, default=os.getenv("MYSQL_PORT", "3306"))
    parser.add_argument("--mysql-user", default=os.getenv("MYSQL_USER", "root"))
    parser.add_argument("--mysql-password", default=os.getenv("MYSQL_PASSWORD", ""))
    parser.add_argument("--mysql-db", default=os.getenv("MYSQL_DB", "online_judge"))
    parser.add_argument("--source-tz", default="+08:00")
    args = parser.parse_args(argv)
    if args.apply != (args.manifest_out is not None):
        parser.error("--manifest-out is required with --apply and only applies to that mode")
    return args


def main(argv=None):
    args = parse_args(argv)
    report = Report()
    with psycopg.connect(args.pg_dsn) as pg:
        if args.dry_run:
            pg.execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        else:
            pg.execute("SET LOCAL synchronous_commit = on")
            pg.execute("""LOCK TABLE language, problem, contest, problem_language, contest_language,
                                     submission, cache_epoch IN SHARE ROW EXCLUSIVE MODE""")
        canonical = require_canonical_languages(pg)
        if args.rollback:
            manifest = json.loads(args.rollback.read_text(encoding="utf-8"))
            rolled_back = rollback_manifest(pg, manifest, canonical)
            summary = {"rolled_back": rolled_back}
        else:
            config = MysqlConfig(args.mysql_host, args.mysql_port, args.mysql_user, args.mysql_password, args.mysql_db)
            with open_mysql(config, streaming=False) as my:
                with my.cursor() as cursor:
                    cursor.execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
                    cursor.execute("START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY")
                changes = list(plan_repairs(pg, my, canonical, parse_tz_offset(args.source_tz), report))
            if args.apply:
                for change in changes:
                    write_change(pg, change)
                save_manifest(args.manifest_out, {
                    "format": 1,
                    "database": database_identity(pg),
                    "canonical_languages": canonical,
                    "changes": [asdict(change) for change in changes],
                })
            summary = {"mode": "apply" if args.apply else "dry-run", "changes": len(changes), **asdict(report)}
            if args.dry_run:
                summary["planned"] = [
                    {"table": change.table, "id": change.id, "before": change.before, "after": change.after}
                    for change in changes
                ]
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
