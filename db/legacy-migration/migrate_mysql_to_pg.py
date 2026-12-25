#!/usr/bin/env python3
"""High-speed, lossless data migration from Legacy MariaDB/MySQL (UJNOJ/HOJ)
to Rhenium PostgreSQL 16+.

Design highlights:
  - Streams large tables from MySQL via server-side unbuffered cursors (SSCursor).
    Buffers testcases one problem at a time for natural sorting.
  - Bulk-loads into PostgreSQL via COPY FROM STDIN (psycopg v3) with parallel workers.
  - Preserves primary keys, password hashes ({bcrypt}/{md5}/raw MD5), and timestamps.
  - Handles legacy data quirks losslessly (MySQL zero dates, NUL bytes in code,
    duplicate emails archived in profile JSONB, contest_problem display_seq collisions,
    role code mapping, language name/ID normalization, clarification tree->thread).
  - Recomputes user_statistics & problem_statistics in-DB, bumps cache_epoch versions,
    resets all IDENTITY/SERIAL sequences (preserving problem.id >= 1000),
    runs ANALYZE, and outputs a full row-count verification report.

Usage:
  pip install -r db/legacy-migration/requirements.txt
  python3 db/legacy-migration/migrate_mysql_to_pg.py \\
      --mysql-host 127.0.0.1 --mysql-port 3306 --mysql-user root --mysql-password secret --mysql-db online_judge \\
      --pg-dsn "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"
"""

from __future__ import annotations

import argparse
import json
import logging
import os
import re
import sys
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from functools import cmp_to_key
from itertools import groupby
from pathlib import Path
from typing import Any, Callable, Iterable
from urllib.parse import unquote

try:
    import pymysql
    import pymysql.cursors
except ImportError as exc:
    sys.exit(f"Missing dependency 'pymysql': {exc}. Run: pip install -r db/legacy-migration/requirements.txt")

try:
    import psycopg
except ImportError as exc:
    sys.exit(f"Missing dependency 'psycopg': {exc}. Run: pip install -r db/legacy-migration/requirements.txt")

sys.path.insert(0, str(Path(__file__).resolve().parent))
from convert_problem_html_to_md import html_to_markdown
from rewrite_media_urls import BASE_REPLACEMENTS, load_json_manifest


logging.basicConfig(
    level=logging.INFO,
    format="%(asctime)s [%(levelname)s] %(message)s",
    datefmt="%H:%M:%S",
)
log = logging.getLogger("rhenium-migrate")


# ---------------------------------------------------------------------------
# Normalization & Helper Utilities
# ---------------------------------------------------------------------------

EXAMPLE_INPUT_RE = re.compile(r"<input>(.*?)</input>", re.DOTALL | re.IGNORECASE)
EXAMPLE_OUTPUT_RE = re.compile(r"<output>(.*?)</output>", re.DOTALL | re.IGNORECASE)
NATURAL_CHUNKS = re.compile(rb"[0-9]+|[^0-9]+")
DEFAULT_HTML_MAX_ID = 2501
TARGET_INIT_HINT = "Initialize an empty database with db/DB_init.sql or scripts/rhenium.sh db-init."
MediaRewriter = Callable[[str | None], str | None]

# Map common legacy role codes (case-insensitive) to Rhenium seeded role codes.
DEFAULT_ROLE_CODE_ALIASES: dict[str, str] = {
    "sysadmin": "sysadmin",
    "sys_admin": "sysadmin",
    "super_admin": "sysadmin",
    "superadmin": "sysadmin",
    "root": "sysadmin",
    "admin": "admin",
    "problem_editor": "problem_editor",
    "problem_admin": "problem_editor",
    "problemadmin": "problem_editor",
    "teacher": "teacher",
    "collaborator": "collaborator",
    "ta": "collaborator",
    "user": "user",
    "default_user": "user",
    "student": "user",
}

# Keep these normalized keys in sync with 0010_expand_language_catalog.sql.
DEFAULT_LANG_NAME_ALIASES: dict[str, str] = {
    "c++": "C++ 11",
    "cpp": "C++ 11",
    "g++": "C++ 11",
    "c++11": "C++ 11",
    "c++ 11": "C++ 11",
    "c++ with o2": "C++ 11 With O2",
    "c++11 with o2": "C++ 11 With O2",
    "c++ 11 with o2": "C++ 11 With O2",
    "c++witho2": "C++ 11 With O2",
    "c++11witho2": "C++ 11 With O2",
    "c++14": "C++ 17",
    "c++ 14": "C++ 17",
    "c++17": "C++ 17",
    "c++ 17": "C++ 17",
    "c++17 with o2": "C++ 17 With O2",
    "c++ 17 with o2": "C++ 17 With O2",
    "c++17witho2": "C++ 17 With O2",
    "c++20": "C++ 20",
    "c++ 20": "C++ 20",
    "c++20 with o2": "C++ 20 With O2",
    "c++ 20 with o2": "C++ 20 With O2",
    "c++20witho2": "C++ 20 With O2",
    "c": "C 11",
    "c11": "C 11",
    "c 11": "C 11",
    "gcc": "C 11",
    "c with o2": "C 11 With O2",
    "c11 with o2": "C 11 With O2",
    "c 11 with o2": "C 11 With O2",
    "cwitho2": "C 11 With O2",
    "c11witho2": "C 11 With O2",
    "python": "Python 3",
    "python3": "Python 3",
    "python 3": "Python 3",
    "java": "Java 17",
    "java17": "Java 17",
    "java 17": "Java 17",
    "rust": "Rust",
    "go": "Go",
    "golang": "Go",
}
CANONICAL_LANGUAGES = frozenset(DEFAULT_LANG_NAME_ALIASES.values())
DEFAULT_SPJ_LANG_ALIASES = {
    key: name for key, name in DEFAULT_LANG_NAME_ALIASES.items() if name.startswith("C++ ")
}

# Tables truncated when --truncate is enabled (preserves role, permission, role_permission,
# system_config, cache_epoch singleton rows, and seeded language rows).
TRUNCATABLE_TABLES: tuple[str, ...] = (
    "user_account",
    "user_statistics",
    "user_role",
    "user_ip_strategy",
    "user_ip_whitelist",
    "login_log",
    "operation_log",
    "problem",
    "problem_case",
    "problem_statistics",
    "problem_language",
    "tag",
    "problem_tag",
    "contest",
    "contest_problem",
    "contest_user",
    "contest_language",
    "contest_collaborator",
    "contest_notification",
    "contest_clarification_thread",
    "contest_clarification_message",
    "submission",
    "submission_case",
    "user_solved_problem",
    "notice",
    "issue",
    "issue_comment",
    "issue_tag",
    "session_revocation_outbox",
)

# Global singleton scopes required in `cache_epoch` (migration 0006).
CACHE_EPOCH_SINGLETON_SCOPES: tuple[str, ...] = (
    "rbac_global",
    "sysadmin_members",
    "config_public",
    "notices_global",
    "tags_global",
    "languages_global",
    "problem_create",
    "contest_create",
    "user_create",
    "issue_create",
)

# Required schema columns verified before loading into a 0001..0014 target.
REQUIRED_SCHEMA_COLUMNS: tuple[tuple[str, str], ...] = (
    ("user_account", "must_change_initial_password"),
    ("problem", "judge_case_mode"),
    ("submission", "judge_version"),
    ("system_config", "revision"),
    ("cache_epoch", "version"),
    ("session_revocation_outbox", "min_session_epoch"),
)

# Role-permission grants introduced in migration 0014 (warned if missing on older targets).
REQUIRED_RBAC_GRANTS_0014: tuple[tuple[str, str], ...] = (
    ("teacher", "user:update"),
    ("admin", "role:assign"),
)

# Minimum next value enforced for specific sequences after COPY (migration 0005).
SEQUENCE_MIN_NEXT_VALUE: dict[tuple[str, str], int] = {
    ("problem", "id"): 1000,
}

# Tables with IDENTITY / SERIAL primary keys whose sequences must be synced after COPY.
SEQUENCE_TABLES: tuple[tuple[str, str], ...] = (
    ("user_account", "id"),
    ("role", "id"),
    ("permission", "id"),
    ("user_ip_whitelist", "id"),
    ("login_log", "id"),
    ("operation_log", "id"),
    ("problem", "id"),
    ("problem_case", "id"),
    ("language", "id"),
    ("tag", "id"),
    ("contest", "id"),
    ("contest_notification", "id"),
    ("contest_clarification_thread", "id"),
    ("contest_clarification_message", "id"),
    ("submission", "id"),
    ("submission_case", "id"),
    ("notice", "id"),
    ("issue", "id"),
    ("issue_comment", "id"),
    ("system_error_log", "id"),
    ("session_revocation_outbox", "id"),
)


@dataclass
class MysqlConfig:
    host: str
    port: int
    user: str
    password: str
    database: str
    charset: str = "utf8mb4"


@dataclass
class MigrationStats:
    table: str
    source_rows: int = 0
    target_rows: int = 0
    skipped_rows: int = 0
    elapsed_sec: float = 0.0
    notes: list[str] = field(default_factory=list)


def parse_tz_offset(tz_str: str) -> timezone:
    m = re.fullmatch(r"([+-])(\d{2}):?(\d{2})", tz_str.strip())
    if not m:
        raise ValueError(f"Invalid timezone offset '{tz_str}', expected e.g. '+08:00' or '+00:00'")
    sign = 1 if m.group(1) == "+" else -1
    hours, minutes = int(m.group(2)), int(m.group(3))
    return timezone(timedelta(hours=sign * hours, minutes=sign * minutes))


def clean_str(val: Any) -> str | None:
    if val is None:
        return None
    if isinstance(val, bytes):
        val = val.decode("utf-8", errors="replace")
    s = str(val).replace("\x00", "")
    return s


def clean_trimmed(val: Any) -> str | None:
    s = clean_str(val)
    if s is None:
        return None
    s = s.strip()
    return s if s else None


MARKDOWN_URL_TOKEN = re.compile(r"""\\[^\r\n]|[()'"<>\r\n]""")
MARKDOWN_LINK_END = re.compile(
    r"""[ \t]*(?:(?:"(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*'|\((?:\\.|[^()\\\r\n])*\))[ \t]*)?\)"""
)
BARE_URL_TOKEN = re.compile(r"""[()"'<>[\]{}，。；：！\s]""")
BARE_WORD_START = re.compile(r"""[ \t]+(?=[^/\s)"'<>[\]{}?#.,;:!，。；：！])""")
BARE_FILE_SUFFIX = re.compile(r"\.[A-Za-z0-9]+$")
BARE_URL_PUNCTUATION = ".,;:!，。；：！"
MEDIA_SEGMENT_END = re.compile(r"[/?#]")


def markdown_media_bounds(text: str, start: int, angle: bool) -> tuple[int, int] | None:
    """Return the URL end and the point after the Markdown link, including its title."""
    if angle:
        end = text.find(">", start)
        if end < 0 or "\n" in text[start:end] or "\r" in text[start:end]:
            return None
        closing = MARKDOWN_LINK_END.match(text, end + 1)
        return end, closing.end() if closing else end + 1

    depth = 0
    for token in MARKDOWN_URL_TOKEN.finditer(text, start):
        char, index = token[0], token.start()
        if char in ("\r", "\n", "<", ">"):
            return None
        if depth == 0 and char in ("(", '"', "'") and index > start and text[index - 1] in " \t":
            if closing := MARKDOWN_LINK_END.match(text, index):
                return start + len(text[start:index].rstrip(" \t")), closing.end()
        if char == "(":
            depth += 1
        elif char == ")":
            if depth == 0:
                return start + len(text[start:index].rstrip(" \t")), index + 1
            depth -= 1
    return None


def bare_url_token_end(text: str, start: int) -> int:
    depth = 0
    first_open = None
    end = len(text)
    for token in BARE_URL_TOKEN.finditer(text, start):
        char = token[0]
        if char == "(":
            if depth == 0:
                first_open = token.start()
            depth += 1
        elif char == ")" and depth:
            depth -= 1
        elif depth and char in " \t":
            continue
        else:
            end = token.start()
            break
    return first_open if depth and first_open is not None else end


def bare_media_end(text: str, start: int) -> int:
    end = bare_url_token_end(text, start)
    # A short extensionless segment followed by a filename-like word is
    # ambiguous in prose. Treat it as one filename, even if the manifest has
    # no entry for it, so "a b.jpg" cannot accidentally take the rename for "a".
    filename = text[start:end]
    if filename and not MEDIA_SEGMENT_END.search(filename) and "." not in filename:
        candidate = end
        while gap := BARE_WORD_START.match(text, candidate):
            start_word = gap.end()
            candidate = bare_url_token_end(text, start_word)
            if candidate == start_word:
                break
            segment_break = MEDIA_SEGMENT_END.search(text, start_word, candidate)
            word_end = segment_break.start() if segment_break else candidate
            word = text[start_word:word_end]
            if BARE_FILE_SUFFIX.search(word.rstrip(BARE_URL_PUNCTUATION)):
                end = candidate
                break
            if segment_break or word[-1] in BARE_URL_PUNCTUATION:
                break
    return start + len(text[start:end].rstrip(BARE_URL_PUNCTUATION))


def build_media_rewriter(legacy_origins: Iterable[str], manifest: Iterable[Any]) -> MediaRewriter:
    canonical_paths = {path.split("/")[-2]: path for _, path in BASE_REPLACEMENTS}
    prefixes = dict(BASE_REPLACEMENTS)
    prefixes.update((path, path) for path in canonical_paths.values())
    paths = tuple(prefixes.items())
    for origin in legacy_origins:
        base = origin.strip().rstrip("/")
        if base:
            prefixes.update((base + path, canonical) for path, canonical in paths)

    names = {}
    destinations = {}
    for index, item in enumerate(manifest, 1):
        if not isinstance(item, dict):
            raise ValueError(f"entry {index}: expected an object")
        category, old_name, new_name = (item.get(key) for key in ("category", "old_name", "new_name"))
        if not isinstance(category, str) or category not in canonical_paths:
            raise ValueError(f"entry {index}: invalid category {category!r}, expected problem, contest or issue")
        if (
            not isinstance(old_name, str)
            or not old_name
            or old_name in (".", "..")
            or "/" in old_name
            or "\x00" in old_name
        ):
            raise ValueError(f"entry {index}: old_name must be a single filename")
        if (
            not isinstance(new_name, str)
            or len(new_name) > 128
            or not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_-]*\.[A-Za-z0-9]+", new_name)
        ):
            raise ValueError(f"entry {index}: new_name must be a safe Rhenium filename")
        if names.setdefault((category, old_name), new_name) != new_name:
            raise ValueError(f"entry {index}: conflicting renames for {category}/{old_name}")
        if destinations.setdefault((category, new_name), old_name) != old_name:
            raise ValueError(f"entry {index}: multiple source filenames map to {category}/{new_name}")

    categories = {path: category for category, path in canonical_paths.items()}
    alternatives = "|".join(re.escape(path) for path in sorted(prefixes, key=len, reverse=True))
    url_start = re.compile(
        r"""(?:(?:\b(?i:src|href)\s*=\s*(?P<quote>["'])[ \t]*)|(?P<markdown>\]\([ \t]*(?P<angle><)?[ \t]*))?"""
        rf"(?P<prefix>{alternatives})"
    )

    def rewrite(text: str | None) -> str | None:
        if text is None:
            return None
        parts = []
        cursor = 0
        # Read only from the original text so a renamed filename never matches again.
        while match := url_start.search(text, cursor):
            start = match.end()
            bounds = None
            if match["quote"]:
                end = text.find(match["quote"], start)
                if end >= 0:
                    bounds = end, end + 1
            elif match["markdown"]:
                bounds = markdown_media_bounds(text, start, match["angle"] is not None)
            if bounds is None:
                end = bare_media_end(text, start)
                bounds = end, end
            end, resume = bounds

            segment_break = MEDIA_SEGMENT_END.search(text, start, end)
            filename_end = segment_break.start() if segment_break else end
            filename = text[start:filename_end]
            if filename:
                canonical = prefixes[match["prefix"]]
                original = unquote(filename, errors="surrogateescape")
                renamed = names.get((categories[canonical], original), filename)
                parts.extend((
                    text[cursor:match.start("prefix")],
                    canonical,
                    renamed,
                    text[filename_end:resume],
                ))
            else:
                parts.append(text[cursor:resume])
            cursor = resume
        parts.append(text[cursor:])
        return "".join(parts)

    return rewrite


DEFAULT_MEDIA_REWRITER = build_media_rewriter((), ())


def digit_chunk_key(chunk: bytes) -> tuple[int, bytes, int]:
    digits = chunk.lstrip(b"0")
    return len(digits), digits, len(chunk)


def natural_cmp(a: str, b: str) -> int:
    """Match rhenium-problem's natural_cmp on UTF-8 bytes."""
    a_bytes, b_bytes = a.encode("utf-8"), b.encode("utf-8")
    a_chunks = NATURAL_CHUNKS.findall(a_bytes)
    b_chunks = NATURAL_CHUNKS.findall(b_bytes)
    for left, right in zip(a_chunks, b_chunks):
        if left.isdigit() and right.isdigit():
            left_key, right_key = digit_chunk_key(left), digit_chunk_key(right)
            order = (left_key > right_key) - (left_key < right_key)
        else:
            order = (left > right) - (left < right)
        if order:
            return order
    if len(a_chunks) != len(b_chunks):
        return (len(a_chunks) > len(b_chunks)) - (len(a_chunks) < len(b_chunks))
    return (a_bytes > b_bytes) - (a_bytes < b_bytes)


def clean_dt(val: Any, src_tz: timezone, fallback: datetime | None = None) -> datetime | None:
    """Convert MySQL datetime/string to timezone-aware datetime, handling '0000-00-00 00:00:00'."""
    if val is None:
        return fallback
    if isinstance(val, datetime):
        if val.year < 1970:
            return fallback
        return val if val.tzinfo is not None else val.replace(tzinfo=src_tz)
    s = str(val).strip()
    if not s or s.startswith("0000-00-00"):
        return fallback
    for fmt in ("%Y-%m-%d %H:%M:%S.%f", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d"):
        try:
            dt = datetime.strptime(s, fmt)
            if dt.year < 1970:
                return fallback
            return dt.replace(tzinfo=src_tz)
        except ValueError:
            continue
    return fallback


def _example_scalar_to_str(val: Any) -> str:
    if val is None:
        return ""
    if isinstance(val, str):
        return val
    if isinstance(val, bool):
        return "true" if val else "false"
    return str(val)


def _parse_indexed_json_map(raw: str) -> dict[str, str] | None:
    """Parse legacy indexed JSON object like '{"0": "1 2", "1": "3 4"}' or '{}'."""
    stripped = raw.strip()
    if not (stripped.startswith("{") and stripped.endswith("}")):
        return None
    try:
        parsed = json.loads(stripped)
    except (ValueError, TypeError):
        return None
    if not isinstance(parsed, dict):
        return None
    result: dict[str, str] = {}
    for k, v in parsed.items():
        if not isinstance(k, str) or not k.isdigit():
            return None
        if isinstance(v, (dict, list)):
            return None
        result[k] = _example_scalar_to_str(v)
    return result


def parse_problem_examples(input_ex: Any, output_ex: Any) -> str:
    """Convert legacy input_examples / output_examples into Rhenium JSONB array."""
    in_s = clean_str(input_ex) or ""
    out_s = clean_str(output_ex) or ""

    if not in_s.strip() and not out_s.strip():
        return "[]"

    in_map = _parse_indexed_json_map(in_s)
    out_map = _parse_indexed_json_map(out_s)
    if in_map is not None or out_map is not None:
        if in_map is not None and out_map is not None:
            keys = sorted(set(in_map.keys()) | set(out_map.keys()), key=int)
            if not keys:
                return "[]"
            pairs = [{"input": in_map.get(k, ""), "output": out_map.get(k, "")} for k in keys]
            return json.dumps(pairs, ensure_ascii=False)
        if in_map is not None:
            keys = sorted(in_map.keys(), key=int)
            if not keys:
                return "[]" if not out_s.strip() else json.dumps([{"input": "", "output": out_s}], ensure_ascii=False)
            pairs = [
                {"input": in_map[k], "output": out_s if idx == 0 else ""}
                for idx, k in enumerate(keys)
            ]
            return json.dumps(pairs, ensure_ascii=False)
        assert out_map is not None
        keys = sorted(out_map.keys(), key=int)
        if not keys:
            return "[]" if not in_s.strip() else json.dumps([{"input": in_s, "output": ""}], ensure_ascii=False)
        pairs = [
            {"input": in_s if idx == 0 else "", "output": out_map[k]}
            for idx, k in enumerate(keys)
        ]
        return json.dumps(pairs, ensure_ascii=False)

    in_tags = EXAMPLE_INPUT_RE.findall(in_s)
    out_tags = EXAMPLE_OUTPUT_RE.findall(out_s)
    if in_tags or out_tags:
        n = max(len(in_tags), len(out_tags))
        pairs = [
            {
                "input": in_tags[i] if i < len(in_tags) else "",
                "output": out_tags[i] if i < len(out_tags) else "",
            }
            for i in range(n)
        ]
        return json.dumps(pairs, ensure_ascii=False)

    return json.dumps([{"input": in_s, "output": out_s}], ensure_ascii=False)


def normalize_lang_key(name: str) -> str:
    return " ".join(name.strip().lower().split())


def normalize_spj_language(raw: Any) -> tuple[str | None, bool]:
    """Normalize legacy problem.spj_language (e.g. 'C++' -> 'C++ 11') for rhenium-judger.
    Returns (normalized_value, was_changed).
    """
    cleaned = clean_trimmed(raw)
    if not cleaned:
        return None, False
    mapped = DEFAULT_SPJ_LANG_ALIASES.get(normalize_lang_key(cleaned))
    if mapped:
        return mapped, mapped != cleaned
    return cleaned[:16], False


def open_mysql(cfg: MysqlConfig, streaming: bool = True) -> pymysql.Connection:
    cursor_cls = pymysql.cursors.SSCursor if streaming else pymysql.cursors.Cursor
    return pymysql.connect(
        host=cfg.host,
        port=cfg.port,
        user=cfg.user,
        password=cfg.password,
        database=cfg.database,
        charset=cfg.charset,
        cursorclass=cursor_cls,
        autocommit=True,
        read_timeout=3600,
        write_timeout=3600,
    )


def open_pg(dsn: str) -> psycopg.Connection:
    conn = psycopg.connect(dsn, autocommit=False)
    with conn.cursor() as cur:
        cur.execute("SET synchronous_commit = off")
        cur.execute("SET work_mem = '256MB'")
        cur.execute("SET maintenance_work_mem = '512MB'")
    conn.commit()
    return conn


def copy_rows(
    pg_conn: psycopg.Connection,
    table: str,
    columns: tuple[str, ...],
    rows: Iterable[tuple[Any, ...]],
    log_every: int = 100_000,
) -> int:
    col_sql = ", ".join(columns)
    stmt = f"COPY {table} ({col_sql}) FROM STDIN"
    count = 0
    with pg_conn.cursor() as cur:
        with cur.copy(stmt) as copy:
            for row in rows:
                copy.write_row(row)
                count += 1
                if log_every and count % log_every == 0:
                    log.info("  [%s] copied %d rows...", table, count)
    pg_conn.commit()
    return count


# ---------------------------------------------------------------------------
# Phase 0: Target Schema Preflight Check
# ---------------------------------------------------------------------------

def require_canonical_languages(pg: psycopg.Connection) -> dict[str, int]:
    with pg.cursor() as cur:
        cur.execute("SELECT name, id FROM language WHERE is_enabled")
        enabled = dict(cur.fetchall())
    missing = CANONICAL_LANGUAGES - enabled.keys()
    if missing:
        raise RuntimeError("Missing or disabled canonical languages: " + ", ".join(sorted(missing)))
    return {name: enabled[name] for name in sorted(CANONICAL_LANGUAGES)}


def verify_target_schema(pg_dsn: str, *, importing: bool = False) -> None:
    """Verify the target PostgreSQL database matches migrations 0001..0014."""
    with open_pg(pg_dsn) as pg:
        with pg.cursor() as cur:
            cur.execute(
                """
                SELECT table_name, column_name
                FROM information_schema.columns
                WHERE table_schema = 'public'
                """
            )
            existing = {(tbl, col) for tbl, col in cur.fetchall()}

            missing = [
                f"{tbl}.{col}"
                for tbl, col in REQUIRED_SCHEMA_COLUMNS
                if (tbl, col) not in existing
            ]
            if missing:
                raise RuntimeError(
                    "Target PostgreSQL schema is missing required columns/tables from migrations 0001..0014: "
                    + ", ".join(missing) + ". " + TARGET_INIT_HINT
                )

            if ("legacy_hustoj_user_binding", "legacy_user_id") not in existing:
                log.warning(
                    "Target PostgreSQL schema is missing table legacy_hustoj_user_binding "
                    "(expected from migration 0013). %s",
                    TARGET_INIT_HINT,
                )

            cur.execute(
                """
                SELECT EXISTS (
                    SELECT 1 FROM pg_constraint
                    WHERE conrelid = 'public.problem'::regclass
                      AND conname = 'chk_problem_visibility' AND contype = 'c'
                )
                """
            )
            if not cur.fetchone()[0]:
                raise RuntimeError(
                    "Target PostgreSQL schema is missing public.problem constraint chk_problem_visibility "
                    "from migrations 0001..0014. " + TARGET_INIT_HINT
                )

            cur.execute(
                """
                SELECT key, value FROM system_config
                WHERE key IN ('site.basic', 'auth.policy', 'home.banners', 'site.features')
                """
            )
            config_rows = {row[0]: row[1] for row in cur.fetchall()}
            missing_keys = sorted(
                {"site.basic", "auth.policy", "home.banners", "site.features"} - set(config_rows)
            )
            if missing_keys:
                log.warning(
                    "Target system_config is missing default keys %s (expected from migration 0009).",
                    missing_keys,
                )
            auth_policy = config_rows.get("auth.policy")
            if isinstance(auth_policy, dict) and "allow_legacy_login" not in auth_policy:
                log.warning(
                    "Target system_config 'auth.policy' is missing 'allow_legacy_login' "
                    "(expected from migration 0013)."
                )

            cur.execute(
                """
                SELECT r.code, p.code
                FROM role_permission rp
                JOIN role r ON r.id = rp.role_id
                JOIN permission p ON p.id = rp.permission_id
                WHERE (r.code = 'teacher' AND p.code = 'user:update')
                   OR (r.code = 'admin' AND p.code = 'role:assign')
                """
            )
            present_grants = {(row[0], row[1]) for row in cur.fetchall()}
            missing_grants = [
                f"{role_code}->{perm_code}"
                for role_code, perm_code in REQUIRED_RBAC_GRANTS_0014
                if (role_code, perm_code) not in present_grants
            ]
            if missing_grants:
                log.warning(
                    "Target RBAC schema is missing role grants %s (expected from migration 0014).",
                    missing_grants,
                )

        require_canonical_languages(pg)
        if importing:
            ensure_no_legacy_bindings(pg)


# ---------------------------------------------------------------------------
# Phase 1: Reference Lookups (Roles & Languages)
# ---------------------------------------------------------------------------

def build_role_mapping(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    custom_role_map: dict[str, str],
) -> dict[int, int]:
    """Map legacy role.id -> Rhenium role.id using role.code aliases."""
    aliases = {**DEFAULT_ROLE_CODE_ALIASES, **{k.lower(): v.lower() for k, v in custom_role_map.items()}}

    with open_pg(pg_dsn) as pg:
        with pg.cursor() as cur:
            cur.execute("SELECT id, code FROM role")
            new_roles = {code.lower(): rid for rid, code in cur.fetchall()}

    if not new_roles:
        raise RuntimeError("Target PostgreSQL 'role' table is empty. Run db/DB_init.sql first.")

    mapping: dict[int, int] = {}
    with open_mysql(mysql_cfg, streaming=False) as my:
        with my.cursor() as cur:
            cur.execute("SELECT id, role, code FROM `role`")
            for old_id, old_name, old_code in cur.fetchall():
                key = (clean_trimmed(old_code) or clean_trimmed(old_name) or "").lower()
                target_code = aliases.get(key, key)
                if target_code in new_roles:
                    mapping[int(old_id)] = new_roles[target_code]
                else:
                    log.warning(
                        "Legacy role id=%s (name=%r, code=%r) has no match in Rhenium roles %s; "
                        "pass --role-map %s=<target_code> if needed.",
                        old_id,
                        old_name,
                        old_code,
                        sorted(new_roles.keys()),
                        key,
                    )
    log.info("Resolved role mapping (old_id -> new_id): %s", mapping)
    return mapping


def build_language_mappings(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
) -> tuple[dict[int, int], dict[str, int]]:
    """Preserve Rhenium's seeded languages, map legacy languages by canonical name,
    and auto-insert any unseen legacy language names so zero submissions or links are lost.
    """
    with open_pg(pg_dsn) as pg:
        canonical_ids = require_canonical_languages(pg)
        with pg.cursor() as cur:
            cur.execute("SELECT id, name FROM language")
            # canonical lower key -> pg language id
            pg_by_name: dict[str, int] = {normalize_lang_key(name): lid for lid, name in cur.fetchall()}

        def ensure_pg_lang(
            raw_name: str,
            description: str | None = None,
            compile_cmd: str | None = None,
            starter_code: str | None = None,
            is_spj: bool = False,
            sort_order: int = 100,
        ) -> int:
            key = normalize_lang_key(raw_name)
            canonical = DEFAULT_LANG_NAME_ALIASES.get(key)
            if canonical is not None:
                return canonical_ids[canonical]
            if key in pg_by_name:
                return pg_by_name[key]

            # Auto-insert legacy-only language into PG so submissions remain 100% lossless.
            display_name = raw_name.strip()[:64] or "Unknown"
            with pg.cursor() as cur:
                cur.execute(
                    """
                    INSERT INTO language (name, description, compile_command, starter_code, is_spj, is_enabled, sort_order)
                    VALUES (%s, %s, %s, %s, %s, FALSE, %s)
                    ON CONFLICT (name) DO UPDATE SET name = EXCLUDED.name
                    RETURNING id
                    """,
                    (
                        display_name,
                        (description or "Migrated legacy language")[:255],
                        compile_cmd,
                        starter_code,
                        is_spj,
                        sort_order,
                    ),
                )
                new_id = int(cur.fetchone()[0])
            pg.commit()
            pg_by_name[normalize_lang_key(display_name)] = new_id
            log.info("Auto-registered legacy language %r -> PG language.id=%d (is_enabled=FALSE)", display_name, new_id)
            return new_id

        old_lid_to_new: dict[int, int] = {}
        lang_name_to_new: dict[str, int] = {}

        with open_mysql(mysql_cfg, streaming=False) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, name, description, compile_command, code_template, is_spj, oj, seq
                    FROM `language`
                    ORDER BY id ASC
                    """
                )
                for old_id, name, desc, cmd, tpl, is_spj, oj, seq in cur.fetchall():
                    # Skip remote-judge-only languages if oj is explicitly non-ME
                    oj_clean = (clean_trimmed(oj) or "ME").upper()
                    if oj_clean != "ME":
                        continue
                    name_clean = clean_trimmed(name)
                    if not name_clean:
                        continue
                    new_id = ensure_pg_lang(
                        raw_name=name_clean,
                        description=clean_trimmed(desc),
                        compile_cmd=clean_str(cmd),
                        starter_code=clean_str(tpl),
                        is_spj=bool(is_spj),
                        sort_order=int(seq or 100),
                    )
                    old_lid_to_new[int(old_id)] = new_id
                    lang_name_to_new[normalize_lang_key(name_clean)] = new_id

                # Also scan distinct language strings used in legacy `judge` table so 100% of
                # submissions resolve in O(1) without ever failing on an unknown language name.
                cur.execute("SELECT DISTINCT `language` FROM `judge`")
                for (raw_lang,) in cur.fetchall():
                    lang_clean = clean_trimmed(raw_lang) or "Unknown"
                    k = normalize_lang_key(lang_clean)
                    if k not in lang_name_to_new:
                        lang_name_to_new[k] = ensure_pg_lang(lang_clean)

    for alias, canonical in DEFAULT_LANG_NAME_ALIASES.items():
        lang_name_to_new[alias] = canonical_ids[canonical]

    log.info(
        "Language mappings ready: %d legacy IDs, %d language names",
        len(old_lid_to_new),
        len(lang_name_to_new),
    )
    return old_lid_to_new, lang_name_to_new


# ---------------------------------------------------------------------------
# Phase 2: Per-Table Streaming Migrators
# ---------------------------------------------------------------------------

def migrate_user_account(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("user_account")
    now = datetime.now(timezone.utc)
    seen_emails: set[str] = set()
    dup_emails = 0

    def gen() -> Iterable[tuple[Any, ...]]:
        nonlocal dup_emails
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, username, password, nickname, school, course, number, realname,
                           email, avatar, signature, title_name, title_color,
                           is_logged_in, status, expire_time, create_time, update_time
                    FROM `user_info`
                    ORDER BY id ASC
                    """
                )
                for row in cur:
                    stats.source_rows += 1
                    (
                        uid, username, password, nickname, school, course, number, realname,
                        email, avatar, signature, title_name, title_color,
                        is_logged_in, status, expire_time, create_time, update_time,
                    ) = row

                    uname = (clean_trimmed(username) or f"user_{uid}").lower()[:64]
                    pwd = clean_trimmed(password) or ""
                    nick = (clean_trimmed(nickname) or uname)[:64]
                    student_no = clean_trimmed(number)
                    if student_no:
                        student_no = student_no[:32]
                    avatar_url = rewrite_media(clean_trimmed(avatar))
                    if avatar_url:
                        avatar_url = avatar_url[:255]

                    profile: dict[str, Any] = {}
                    if v := clean_trimmed(school):
                        profile["school"] = v
                    if v := clean_trimmed(course):
                        profile["major"] = v
                    if v := clean_trimmed(realname):
                        profile["real_name"] = v
                    if v := clean_str(signature):
                        if v.strip():
                            profile["signature"] = v
                    if v := clean_trimmed(title_name):
                        profile["title_name"] = v
                    if v := clean_trimmed(title_color):
                        profile["title_color"] = v

                    email_clean = clean_trimmed(email)
                    if email_clean:
                        email_norm = email_clean.lower()[:128]
                        if email_norm in seen_emails:
                            dup_emails += 1
                            profile["legacy_duplicate_email"] = email_clean
                            email_clean = None
                        else:
                            seen_emails.add(email_norm)
                            email_clean = email_norm

                    created_at = clean_dt(create_time, src_tz, now)
                    updated_at = clean_dt(update_time, src_tz, created_at)
                    expire_at = clean_dt(expire_time, src_tz, None)

                    yield (
                        int(uid),
                        uname,
                        pwd,
                        nick,
                        email_clean,
                        student_no,
                        avatar_url,
                        json.dumps(profile, ensure_ascii=False),
                        bool(is_logged_in),
                        False,
                        bool(status),
                        expire_at,
                        created_at,
                        updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "user_account",
            (
                "id", "username", "password_hash", "nickname", "email", "student_no",
                "avatar_url", "profile", "password_initialized", "must_change_initial_password",
                "is_disabled", "expire_at", "created_at", "updated_at",
            ),
            gen(),
        )
    if dup_emails:
        stats.notes.append(f"{dup_emails} duplicate emails preserved in profile.legacy_duplicate_email")
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_user_role(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    role_map: dict[int, int],
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("user_role")
    now = datetime.now(timezone.utc)
    seen: set[tuple[int, int]] = set()
    unmapped = 0

    def gen() -> Iterable[tuple[Any, ...]]:
        nonlocal unmapped
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT uid, role_id, create_time FROM `user_role` ORDER BY id ASC")
                for uid, old_rid, create_time in cur:
                    stats.source_rows += 1
                    new_rid = role_map.get(int(old_rid))
                    if new_rid is None:
                        unmapped += 1
                        stats.skipped_rows += 1
                        continue
                    pair = (int(uid), new_rid)
                    if pair in seen:
                        stats.skipped_rows += 1
                        continue
                    seen.add(pair)
                    yield (pair[0], pair[1], clean_dt(create_time, src_tz, now))

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(pg, "user_role", ("user_id", "role_id", "created_at"), gen(), log_every=0)
    if unmapped:
        stats.notes.append(f"{unmapped} rows skipped due to unmapped legacy role_id")
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_user_ip_strategy(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("user_ip_strategy")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT user_id, ipv4_mode, ipv6_mode, ip_scope, is_enabled,
                           remark, created_user_id, expire_time, update_time
                    FROM `user_ip_strategy`
                    """
                )
                for row in cur:
                    stats.source_rows += 1
                    uid, v4, v6, scope, enabled, remark, created_by, expire_t, upd_t = row
                    yield (
                        int(uid),
                        clean_trimmed(v4) or "ALLOW_ALL",
                        clean_trimmed(v6) or "ALLOW_ALL",
                        clean_trimmed(scope) or "ALL",
                        bool(enabled),
                        clean_trimmed(remark),
                        int(created_by),
                        clean_dt(expire_t, src_tz, None),
                        clean_dt(upd_t, src_tz, now),
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "user_ip_strategy",
            (
                "user_id", "ipv4_mode", "ipv6_mode", "ip_scope", "is_enabled",
                "remark", "created_by", "expire_at", "updated_at",
            ),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_user_ip_whitelist(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("user_ip_whitelist")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT id, user_id, ip_cidr, ip_type, update_time FROM `user_ip_whitelist`")
                for wid, uid, cidr, ip_type, upd_t in cur:
                    stats.source_rows += 1
                    yield (
                        int(wid),
                        int(uid),
                        (clean_trimmed(cidr) or "")[:70],
                        clean_trimmed(ip_type) or "IPv4",
                        clean_dt(upd_t, src_tz, now),
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "user_ip_whitelist",
            ("id", "user_id", "ip_cidr", "ip_type", "updated_at"),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_login_log(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("login_log")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, user_id, username, ip, login_status, failure_reason, user_agent, login_time
                    FROM `login_log`
                    """
                )
                for lid, uid, uname, ip, status, reason, ua, ltime in cur:
                    stats.source_rows += 1
                    yield (
                        int(lid),
                        int(uid) if uid is not None else None,
                        (clean_trimmed(uname) or "")[:64],
                        (clean_trimmed(ip) or "0.0.0.0")[:46],
                        bool(status),
                        clean_str(reason)[:255] if reason is not None else None,
                        clean_str(ua),
                        clean_dt(ltime, src_tz, now),
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "login_log",
            ("id", "user_id", "username", "ip", "is_success", "failure_reason", "user_agent", "created_at"),
            gen(),
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_operation_log(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("operation_log")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, type, content, user_id, name, operation_time,
                           target_id, target_type, ip_address, status, remark, create_time
                    FROM `operation_log`
                    """
                )
                for row in cur:
                    stats.source_rows += 1
                    (
                        oid, op_type, content, uid, name, op_time,
                        target_id, target_type, ip_addr, status, remark, create_time,
                    ) = row

                    summary = clean_trimmed(name) or clean_trimmed(remark)
                    if summary:
                        summary = summary[:255]

                    content_s = clean_str(content)
                    remark_s = clean_trimmed(remark)
                    ip_full = clean_trimmed(ip_addr)
                    ip_short = ip_full[:64] if ip_full else None

                    detail_obj: dict[str, Any] = {}
                    if content_s:
                        try:
                            parsed = json.loads(content_s)
                            if isinstance(parsed, dict):
                                detail_obj.update(parsed)
                            else:
                                detail_obj["content"] = parsed
                        except Exception:
                            detail_obj["content"] = content_s
                    if remark_s and remark_s != summary:
                        detail_obj["remark"] = remark_s
                    if ip_full and len(ip_full) > 64:
                        detail_obj["full_ip_address"] = ip_full

                    detail_json = json.dumps(detail_obj, ensure_ascii=False) if detail_obj else None
                    created_at = clean_dt(op_time, src_tz, None) or clean_dt(create_time, src_tz, now)

                    yield (
                        int(oid),
                        int(uid),
                        (clean_trimmed(op_type) or "UNKNOWN")[:50],
                        clean_trimmed(target_type)[:50] if clean_trimmed(target_type) else None,
                        int(target_id) if target_id is not None else None,
                        summary,
                        detail_json,
                        ip_short,
                        True if status is None else bool(status),
                        created_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "operation_log",
            (
                "id", "user_id", "op_type", "target_type", "target_id",
                "summary", "detail", "ip_address", "is_success", "created_at",
            ),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_problem(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    html_max_id: int | None = DEFAULT_HTML_MAX_ID,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("problem")
    now = datetime.now(timezone.utc)
    normalized_spj_langs = 0
    converted_html_fields = 0

    def statement_text(raw: Any, pid: int) -> str | None:
        nonlocal converted_html_fields
        # HTML attribute quotes delimit filenames that Markdown would leave unquoted.
        text = rewrite_media(clean_str(raw))
        if html_max_id is not None and pid <= html_max_id:
            text, changed = html_to_markdown(text)
            converted_html_fields += changed
        return text

    def gen() -> Iterable[tuple[Any, ...]]:
        nonlocal normalized_spj_langs
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, display_id, judge_mode, judge_case_mode, title,
                           time_limit, memory_limit, stack_limit,
                           description, input, output, input_examples, output_examples,
                           hint, auth, code_share, spj_code, spj_language,
                           is_remove_end_blank, open_case_result,
                           created_user, modified_user, create_time, update_time
                    FROM `problem`
                    ORDER BY id ASC
                    """
                )
                for row in cur:
                    stats.source_rows += 1
                    (
                        pid, display_id, judge_mode, judge_case_mode, title,
                        time_lim, mem_lim, stack_lim,
                        desc, inp, outp, inp_ex, out_ex,
                        hint, auth, code_share, spj_code, spj_lang,
                        rm_blank, open_case,
                        created_by, updated_by, create_t, update_t,
                    ) = row

                    jm = (clean_trimmed(judge_mode) or "default").lower()
                    if jm not in ("default", "spj", "interactive"):
                        jm = "default"

                    jcm = (clean_trimmed(judge_case_mode) or "fail_fast").lower()
                    if jcm not in ("fail_fast", "all_cases"):
                        jcm = "fail_fast"

                    spj_lang_norm, spj_changed = normalize_spj_language(spj_lang)
                    if spj_changed:
                        normalized_spj_langs += 1

                    pid = int(pid)
                    created_at = clean_dt(create_t, src_tz, now)
                    updated_at = clean_dt(update_t, src_tz, created_at)

                    yield (
                        pid,
                        clean_trimmed(display_id)[:32] if clean_trimmed(display_id) else None,
                        (clean_trimmed(title) or f"Problem {pid}")[:128],
                        statement_text(desc, pid),
                        statement_text(inp, pid),
                        statement_text(outp, pid),
                        parse_problem_examples(inp_ex, out_ex),
                        statement_text(hint, pid),
                        1 if auth == 1 else 2,
                        jm,
                        jcm,
                        clean_str(spj_code),
                        spj_lang_norm,
                        int(time_lim if time_lim is not None else 1000),
                        int(mem_lim if mem_lim is not None else 512),
                        int(stack_lim if stack_lim is not None else 128),
                        bool(rm_blank),
                        bool(code_share),
                        bool(open_case),
                        1,
                        int(created_by if created_by is not None else 1),
                        int(updated_by if updated_by is not None else 1),
                        created_at,
                        updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "problem",
            (
                "id", "display_id", "title", "description", "input_desc", "output_desc",
                "examples", "hint", "visibility", "judge_mode", "judge_case_mode",
                "spj_code", "spj_language", "time_limit_ms", "memory_limit_mb",
                "stack_limit_mb", "remove_end_blank", "code_share", "open_case_result",
                "judge_version", "created_by", "updated_by", "created_at", "updated_at",
            ),
            gen(),
            log_every=0,
        )
    if normalized_spj_langs:
        stats.notes.append(f"{normalized_spj_langs} spj_language value(s) normalized to Rhenium SPJ language")
    if html_max_id is not None:
        stats.notes.append(f"{converted_html_fields} problem statement field(s) converted from HTML to Markdown")
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_problem_case(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    testcase_renames: dict[tuple[int, str], str] | None = None,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("problem_case")
    now = datetime.now(timezone.utc)
    renames = testcase_renames or {}
    stem_key = cmp_to_key(natural_cmp)

    def testcase_filename(pid: int, raw: Any) -> str:
        name = clean_str(raw) or ""
        return renames.get((pid, name), name).strip()[:64]

    def case_sort_key(case: tuple[int, str, str, Any, Any, Any]) -> tuple[Any, bytes, bytes, int]:
        cid, input_file, output_file, *_ = case
        return (
            stem_key(input_file.removesuffix(".in")),
            input_file.encode("utf-8"),
            output_file.encode("utf-8"),
            cid,
        )

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, pid, input, output, status, create_time, update_time
                    FROM `problem_case`
                    ORDER BY pid ASC, id ASC
                    """
                )
                for pid, problem_rows in groupby(cur, key=lambda row: int(row[1])):
                    cases = (
                        (int(cid), testcase_filename(pid, inp), testcase_filename(pid, outp),
                         status, create_t, update_t)
                        for cid, _, inp, outp, status, create_t, update_t in problem_rows
                    )
                    for seq, case in enumerate(sorted(cases, key=case_sort_key)):
                        cid, input_file, output_file, status, create_t, update_t = case
                        stats.source_rows += 1
                        created_at = clean_dt(create_t, src_tz, now)
                        updated_at = clean_dt(update_t, src_tz, created_at)
                        # Legacy problem_case.status: 0=available, 1=disabled
                        is_enabled = (int(status) == 0) if status is not None else True
                        yield (cid, pid, input_file, output_file, seq, is_enabled, created_at, updated_at)

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "problem_case",
            ("id", "problem_id", "input_file", "output_file", "sort_order", "is_enabled", "created_at", "updated_at"),
            gen(),
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_problem_language(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    old_lid_to_new: dict[int, int],
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("problem_language")
    now = datetime.now(timezone.utc)
    seen: set[tuple[int, int]] = set()

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT pid, lid, create_time FROM `problem_language` ORDER BY id ASC")
                for pid, old_lid, create_t in cur:
                    stats.source_rows += 1
                    new_lid = old_lid_to_new.get(int(old_lid))
                    if new_lid is None:
                        stats.skipped_rows += 1
                        continue
                    pair = (int(pid), new_lid)
                    if pair in seen:
                        stats.skipped_rows += 1
                        continue
                    seen.add(pair)
                    yield (pair[0], pair[1], clean_dt(create_t, src_tz, now))

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(pg, "problem_language", ("problem_id", "language_id", "created_at"), gen(), log_every=0)
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_tag(mysql_cfg: MysqlConfig, pg_dsn: str) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("tag")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT id, name, color, status, description FROM `labels` ORDER BY id ASC")
                for tid, name, color, status, desc in cur:
                    stats.source_rows += 1
                    yield (
                        int(tid),
                        (clean_trimmed(name) or f"tag_{tid}")[:64],
                        clean_trimmed(color)[:7] if clean_trimmed(color) else None,
                        bool(status),
                        clean_trimmed(desc)[:255] if clean_trimmed(desc) else None,
                        now,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "tag",
            ("id", "name", "color", "is_enabled", "description", "created_at"),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_problem_tag(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("problem_tag")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT problem_id, label_id, create_time FROM `problem_tag`")
                for pid, lid, create_t in cur:
                    stats.source_rows += 1
                    yield (int(pid), int(lid), clean_dt(create_t, src_tz, now))

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(pg, "problem_tag", ("problem_id", "tag_id", "created_at"), gen(), log_every=0)
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_contest(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("contest")
    now = datetime.now(timezone.utc)
    auth_map = {0: "public", 1: "private", 2: "protected"}

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, uid, title, description, auth, password, visible,
                           is_hide_admin_user, open_case_result, code_share,
                           start_time, end_time, create_time, update_time
                    FROM `contest`
                    ORDER BY id ASC
                    """
                )
                for row in cur:
                    stats.source_rows += 1
                    (
                        cid, uid, title, desc, auth, pwd, visible,
                        hide_admin, open_case, code_share,
                        start_t, end_t, create_t, update_t,
                    ) = row
                    created_at = clean_dt(create_t, src_tz, now)
                    updated_at = clean_dt(update_t, src_tz, created_at)
                    start_dt = clean_dt(start_t, src_tz, created_at)
                    end_dt = clean_dt(end_t, src_tz, start_dt)
                    yield (
                        int(cid),
                        int(uid),
                        (clean_trimmed(title) or f"Contest {cid}")[:128],
                        rewrite_media(clean_str(desc)),
                        auth_map.get(int(auth if auth is not None else 0), "private"),
                        clean_trimmed(pwd)[:128] if clean_trimmed(pwd) else None,
                        bool(visible),
                        bool(hide_admin),
                        bool(open_case or 0),
                        bool(code_share or 0),
                        start_dt,
                        end_dt,
                        created_at,
                        updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "contest",
            (
                "id", "creator_id", "title", "description", "access_mode", "password_hash",
                "is_visible", "hide_admin_in_rank", "open_case_result", "code_share",
                "start_time", "end_time", "created_at", "updated_at",
            ),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_contest_problem(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("contest_problem")
    now = datetime.now(timezone.utc)
    used_seqs: dict[int, set[int]] = {}
    reassigned = 0

    def gen() -> Iterable[tuple[Any, ...]]:
        nonlocal reassigned
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT contest_id, problem_id, display_id, create_time
                    FROM `contest_problem`
                    ORDER BY contest_id ASC, display_id ASC, id ASC
                    """
                )
                for cid, pid, disp_id, create_t in cur:
                    stats.source_rows += 1
                    cid_i = int(cid)
                    seq = int(disp_id)
                    bucket = used_seqs.setdefault(cid_i, set())
                    if seq in bucket:
                        reassigned += 1
                        seq = max(bucket) + 1
                    bucket.add(seq)
                    yield (
                        cid_i,
                        int(pid),
                        seq,
                        None,
                        None,
                        None,
                        clean_dt(create_t, src_tz, now),
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "contest_problem",
            ("contest_id", "problem_id", "display_seq", "time_limit_ms", "memory_limit_mb", "stack_limit_mb", "created_at"),
            gen(),
            log_every=0,
        )
    if reassigned:
        stats.notes.append(f"{reassigned} duplicate display_seq values auto-reassigned within contest")
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_contest_user(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("contest_user")
    now = datetime.now(timezone.utc)
    seen: set[tuple[int, int]] = set()

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT contest_id, user_id, create_time FROM `contest_user`")
                for cid, uid, create_t in cur:
                    stats.source_rows += 1
                    if cid is None or uid is None:
                        stats.skipped_rows += 1
                        continue
                    pair = (int(cid), int(uid))
                    if pair in seen:
                        stats.skipped_rows += 1
                        continue
                    seen.add(pair)
                    yield (pair[0], pair[1], clean_dt(create_t, src_tz, now))

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(pg, "contest_user", ("contest_id", "user_id", "created_at"), gen())
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_contest_language(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    old_lid_to_new: dict[int, int],
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("contest_language")
    now = datetime.now(timezone.utc)
    seen: set[tuple[int, int]] = set()

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT contest_id, language_id, create_time FROM `contest_language` ORDER BY id")
                for cid, old_lid, create_t in cur:
                    stats.source_rows += 1
                    new_lid = old_lid_to_new.get(int(old_lid))
                    if new_lid is None:
                        stats.skipped_rows += 1
                        continue
                    pair = (int(cid), new_lid)
                    if pair in seen:
                        stats.skipped_rows += 1
                        continue
                    seen.add(pair)
                    yield (pair[0], pair[1], clean_dt(create_t, src_tz, now))

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(pg, "contest_language", ("contest_id", "language_id", "created_at"), gen(), log_every=0)
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_contest_collaborator(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("contest_collaborator")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT contest_id, user_id, create_time FROM `contest_collaborator`")
                for cid, uid, create_t in cur:
                    stats.source_rows += 1
                    yield (int(cid), int(uid), clean_dt(create_t, src_tz, now))

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(pg, "contest_collaborator", ("contest_id", "user_id", "created_at"), gen(), log_every=0)
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_contest_notification(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("contest_notification")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    "SELECT id, contest_id, user_id, title, content, create_time FROM `contest_notifications`"
                )
                for nid, cid, uid, title, content, create_t in cur:
                    stats.source_rows += 1
                    created_at = clean_dt(create_t, src_tz, now)
                    yield (
                        int(nid),
                        int(cid),
                        int(uid),
                        (clean_trimmed(title) or "Notification")[:255],
                        rewrite_media(clean_str(content)) or "",
                        created_at,
                        created_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "contest_notification",
            ("id", "contest_id", "author_id", "title", "content", "created_at", "updated_at"),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_contest_clarifications(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> list[MigrationStats]:
    """Split legacy self-referencing `contest_clarification` into
    `contest_clarification_thread` and `contest_clarification_message`.
    """
    t0 = time.monotonic()
    now = datetime.now(timezone.utc)
    thread_stats = MigrationStats("contest_clarification_thread")
    msg_stats = MigrationStats("contest_clarification_message")

    with open_mysql(mysql_cfg, streaming=False) as my:
        with my.cursor() as cur:
            cur.execute(
                """
                SELECT id, parent_id, contest_id, user_id, is_from_admin, is_read, content, create_time
                FROM `contest_clarification`
                ORDER BY id ASC
                """
            )
            all_rows = cur.fetchall()

    msg_stats.source_rows = len(all_rows)
    by_id: dict[int, tuple[Any, ...]] = {int(r[0]): r for r in all_rows}

    def find_root(row_id: int) -> int:
        visited: set[int] = set()
        curr = row_id
        while True:
            visited.add(curr)
            pid = by_id[curr][1]
            if pid is None or int(pid) == 0 or int(pid) not in by_id or int(pid) in visited:
                return curr
            curr = int(pid)

    threads: dict[int, list[tuple[Any, ...]]] = {}
    for r in all_rows:
        root_id = find_root(int(r[0]))
        threads.setdefault(root_id, []).append(r)

    thread_stats.source_rows = len(threads)
    thread_rows: list[tuple[Any, ...]] = []
    msg_rows: list[tuple[Any, ...]] = []

    for root_id, items in sorted(threads.items()):
        items.sort(key=lambda x: int(x[0]))
        root = by_id[root_id]
        contest_id = int(root[2])
        # Pick the student user_id (prefer root, fallback to first non-admin sender)
        student_uid = int(root[3])
        if bool(root[4]):
            for item in items:
                if not bool(item[4]):
                    student_uid = int(item[3])
                    break

        root_text = " ".join((clean_str(root[6]) or "").split())
        title = (root_text[:120] or f"Clarification #{root_id}")[:128]
        has_admin_reply = any(bool(it[4]) for it in items)
        status = 1 if has_admin_reply else 0
        admin_unread = sum(1 for it in items if (not bool(it[4])) and (not bool(it[5])))
        user_unread = sum(1 for it in items if bool(it[4]) and (not bool(it[5])))
        last_replied_by = int(items[-1][3])
        created_at = clean_dt(root[7], src_tz, now)
        last_msg_at = max(clean_dt(it[7], src_tz, created_at) for it in items)

        thread_rows.append(
            (
                root_id,
                contest_id,
                student_uid,
                None,
                title,
                status,
                admin_unread,
                user_unread,
                last_replied_by,
                last_msg_at,
                created_at,
                last_msg_at,
            )
        )
        for it in items:
            msg_rows.append(
                (
                    int(it[0]),
                    root_id,
                    int(it[3]),
                    bool(it[4]),
                    rewrite_media(clean_str(it[6])) or "",
                    clean_dt(it[7], src_tz, created_at),
                )
            )

    with open_pg(pg_dsn) as pg:
        thread_stats.target_rows = copy_rows(
            pg,
            "contest_clarification_thread",
            (
                "id", "contest_id", "user_id", "problem_id", "title", "status",
                "admin_unread_count", "user_unread_count", "last_replied_by",
                "last_message_at", "created_at", "updated_at",
            ),
            thread_rows,
            log_every=0,
        )
        msg_stats.target_rows = copy_rows(
            pg,
            "contest_clarification_message",
            ("id", "thread_id", "sender_id", "is_from_admin", "content", "created_at"),
            msg_rows,
            log_every=0,
        )

    elapsed = time.monotonic() - t0
    thread_stats.elapsed_sec = elapsed
    msg_stats.elapsed_sec = elapsed
    return [thread_stats, msg_stats]


def migrate_submission(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    lang_name_to_new: dict[str, int],
) -> MigrationStats:
    """Stream 1M+ rows from legacy `judge` -> Rhenium `submission` via COPY FROM STDIN."""
    t0 = time.monotonic()
    stats = MigrationStats("submission")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT submit_id, p_id, u_id, cid, language, status,
                           code, time, memory, error_message, judger, ip,
                           create_time, update_time
                    FROM `judge`
                    """
                )
                for row in cur:
                    stats.source_rows += 1
                    (
                        sid, pid, uid, cid, lang_name, status,
                        code, time_ms, mem_kb, err_msg, judger, ip,
                        create_t, update_t,
                    ) = row

                    cid_val = int(cid) if (cid is not None and int(cid) > 0) else None
                    lang_key = normalize_lang_key(clean_trimmed(lang_name) or "Unknown")
                    if lang_key not in lang_name_to_new:
                        raise RuntimeError(f"Submission {sid} has an unmapped language: {lang_name!r}")
                    lang_id = lang_name_to_new[lang_key]

                    code_s = clean_str(code) or ""
                    code_bytes = len(code_s.encode("utf-8"))
                    created_at = clean_dt(create_t, src_tz, now)
                    updated_at = clean_dt(update_t, src_tz, created_at)

                    yield (
                        int(sid),
                        int(pid),
                        int(uid),
                        cid_val,
                        lang_id,
                        int(status),
                        1,
                        code_s,
                        code_bytes,
                        max(0, int(time_ms or 0)),
                        max(0, int(mem_kb or 0)),
                        clean_str(err_msg),
                        clean_trimmed(judger)[:64] if clean_trimmed(judger) else None,
                        (clean_trimmed(ip) or "0.0.0.0")[:46],
                        created_at,
                        updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "submission",
            (
                "id", "problem_id", "user_id", "contest_id", "language_id", "status",
                "judge_version", "code", "code_bytes", "time_ms", "memory_kb",
                "error_message", "judger_node", "client_ip", "created_at", "updated_at",
            ),
            gen(),
            log_every=100_000,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_submission_case(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("submission_case")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, submit_id, case_id, seq, status, time, memory, user_output, create_time
                    FROM `judge_case`
                    """
                )
                for row in cur:
                    stats.source_rows += 1
                    cid, sid, case_id, seq, status, time_ms, mem_kb, user_out, create_t = row
                    yield (
                        int(cid),
                        int(sid),
                        int(case_id),
                        int(seq if seq is not None else 0),
                        int(status),
                        max(0, int(time_ms or 0)),
                        max(0, int(mem_kb or 0)),
                        clean_str(user_out),
                        clean_dt(create_t, src_tz, now),
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "submission_case",
            ("id", "submission_id", "case_id", "seq", "status", "time_ms", "memory_kb", "checker_message", "created_at"),
            gen(),
            log_every=50_000,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_user_solved_problem(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("user_solved_problem")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT user_id, problem_id, submit_id, is_solved, solved_time, create_time, update_time
                    FROM `user_solved_problem`
                    """
                )
                for uid, pid, sid, is_solved, solved_t, create_t, update_t in cur:
                    stats.source_rows += 1
                    created_at = clean_dt(create_t, src_tz, now)
                    updated_at = clean_dt(update_t, src_tz, created_at)
                    yield (
                        int(uid),
                        int(pid),
                        int(sid) if sid is not None else None,
                        bool(is_solved or 0),
                        clean_dt(solved_t, src_tz, None),
                        created_at,
                        updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "user_solved_problem",
            ("user_id", "problem_id", "submission_id", "is_solved", "solved_at", "created_at", "updated_at"),
            gen(),
            log_every=100_000,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_notice(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("notice")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, title, content, author_id, visible, update_user_id, create_time, update_time
                    FROM `notices`
                    """
                )
                for nid, title, content, author_id, visible, upd_uid, create_t, update_t in cur:
                    stats.source_rows += 1
                    created_at = clean_dt(create_t, src_tz, now)
                    updated_at = clean_dt(update_t, src_tz, created_at)
                    yield (
                        int(nid),
                        (clean_trimmed(title) or f"Notice {nid}")[:128],
                        rewrite_media(clean_str(content)) or "",
                        int(author_id),
                        bool(visible),
                        False,
                        0,
                        int(upd_uid) if upd_uid is not None else None,
                        created_at,
                        updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "notice",
            (
                "id", "title", "content", "author_id", "is_visible",
                "is_pinned", "pin_priority", "updated_by", "created_at", "updated_at",
            ),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_issue(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("issue")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, user_id, title, description, status, visible, priority, create_time, update_time
                    FROM `issues`
                    """
                )
                for iid, uid, title, desc, status, visible, priority, create_t, update_t in cur:
                    stats.source_rows += 1
                    created_at = clean_dt(create_t, src_tz, now)
                    updated_at = clean_dt(update_t, src_tz, created_at)
                    yield (
                        int(iid),
                        int(uid) if uid is not None else 1,
                        (clean_trimmed(title) or f"Issue {iid}")[:64],
                        rewrite_media(clean_str(desc)),
                        int(status if status is not None else 0),
                        bool(visible),
                        int(priority if priority is not None else 0),
                        created_at,
                        updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "issue",
            ("id", "user_id", "title", "description", "status", "is_visible", "priority", "created_at", "updated_at"),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_issue_comment(
    mysql_cfg: MysqlConfig,
    pg_dsn: str,
    src_tz: timezone,
    *,
    rewrite_media: MediaRewriter = DEFAULT_MEDIA_REWRITER,
) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("issue_comment")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT id, issue_id, user_id, content, create_time, update_time FROM `comments`")
                for cid, iid, uid, content, create_t, update_t in cur:
                    stats.source_rows += 1
                    created_at = clean_dt(create_t, src_tz, now)
                    updated_at = clean_dt(update_t, src_tz, created_at)
                    yield (
                        int(cid), int(iid), int(uid),
                        rewrite_media(clean_str(content)) or "",
                        created_at, updated_at,
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "issue_comment",
            ("id", "issue_id", "user_id", "content", "created_at", "updated_at"),
            gen(),
            log_every=0,
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_issue_tag(mysql_cfg: MysqlConfig, pg_dsn: str) -> MigrationStats:
    t0 = time.monotonic()
    stats = MigrationStats("issue_tag")

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute("SELECT issue_id, label_id FROM `issue_label`")
                for iid, lid in cur:
                    stats.source_rows += 1
                    yield (int(iid), int(lid))

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(pg, "issue_tag", ("issue_id", "tag_id"), gen(), log_every=0)
    stats.elapsed_sec = time.monotonic() - t0
    return stats


def migrate_legacy_error_log(mysql_cfg: MysqlConfig, pg_dsn: str, src_tz: timezone) -> MigrationStats:
    """Optional migration of legacy `log_error` -> `system_error_log`."""
    t0 = time.monotonic()
    stats = MigrationStats("system_error_log")
    now = datetime.now(timezone.utc)

    def gen() -> Iterable[tuple[Any, ...]]:
        with open_mysql(mysql_cfg, streaming=True) as my:
            with my.cursor() as cur:
                cur.execute(
                    """
                    SELECT id, timestamp, error_level, exception_class, error_message,
                           request_uri, http_method, client_ip
                    FROM `log_error`
                    """
                )
                for eid, ts, level, exc_cls, msg, uri, method, ip in cur:
                    stats.source_rows += 1
                    lvl = (clean_trimmed(level) or "ERROR").upper()[:16]
                    if lvl == "WARNING":
                        lvl = "WARN"
                    ctx = {
                        "legacy": True,
                        "exception_class": clean_trimmed(exc_cls),
                        "request_uri": clean_trimmed(uri),
                        "http_method": clean_trimmed(method),
                        "client_ip": clean_trimmed(ip),
                    }
                    yield (
                        int(eid),
                        "api",
                        lvl,
                        None,
                        "LEGACY_ERROR",
                        (clean_str(msg) or clean_trimmed(exc_cls) or "Legacy error")[:4000],
                        clean_str(msg),
                        json.dumps(ctx, ensure_ascii=False),
                        True,
                        clean_dt(ts, src_tz, now),
                    )

    with open_pg(pg_dsn) as pg:
        stats.target_rows = copy_rows(
            pg,
            "system_error_log",
            ("id", "service", "level", "trace_id", "error_code", "message", "detail", "context", "is_resolved", "created_at"),
            gen(),
        )
    stats.elapsed_sec = time.monotonic() - t0
    return stats


# ---------------------------------------------------------------------------
# Phase 3: Post-Load Statistics Recomputation, Sequence Sync & Analyze
# ---------------------------------------------------------------------------

def recompute_statistics(pg_dsn: str) -> list[MigrationStats]:
    results: list[MigrationStats] = []
    with open_pg(pg_dsn) as pg:
        # 1. user_statistics (derived cleanly from submission + user_solved_problem)
        t0 = time.monotonic()
        with pg.cursor() as cur:
            cur.execute(
                """
                INSERT INTO user_statistics (
                    user_id, solved_count, submission_count, ac_count, last_solved_at, updated_at
                )
                SELECT
                    u.id,
                    COALESCE(sp.solved_count, 0),
                    COALESCE(s.submission_count, 0),
                    COALESCE(s.ac_count, 0),
                    sp.last_solved_at,
                    NOW()
                FROM user_account AS u
                LEFT JOIN (
                    SELECT
                        user_id,
                        COUNT(*) FILTER (WHERE status NOT IN (5, 6, 7, 10))::INTEGER AS submission_count,
                        COUNT(*) FILTER (WHERE status = 0)::INTEGER AS ac_count
                    FROM submission
                    GROUP BY user_id
                ) AS s ON s.user_id = u.id
                LEFT JOIN (
                    SELECT
                        user_id,
                        COUNT(*) FILTER (WHERE is_solved)::INTEGER AS solved_count,
                        MAX(solved_at) FILTER (WHERE is_solved) AS last_solved_at
                    FROM user_solved_problem
                    GROUP BY user_id
                ) AS sp ON sp.user_id = u.id
                ON CONFLICT (user_id) DO UPDATE SET
                    solved_count     = EXCLUDED.solved_count,
                    submission_count = EXCLUDED.submission_count,
                    ac_count         = EXCLUDED.ac_count,
                    last_solved_at   = EXCLUDED.last_solved_at,
                    updated_at       = NOW()
                """
            )
            us_rows = cur.rowcount
        pg.commit()
        results.append(
            MigrationStats(
                table="user_statistics",
                source_rows=us_rows,
                target_rows=us_rows,
                elapsed_sec=time.monotonic() - t0,
                notes=["recomputed from submission + user_solved_problem"],
            )
        )

        # 2. problem_statistics (idempotent recomputation from submission fact table)
        t1 = time.monotonic()
        with pg.cursor() as cur:
            cur.execute(
                """
                INSERT INTO problem_statistics (
                    problem_id, submission_count, ac_count, wa_count, tle_count,
                    mle_count, re_count, ce_count, other_count, updated_at
                )
                SELECT
                    p.id,
                    COALESCE(s.submission_count, 0),
                    COALESCE(s.ac_count, 0),
                    COALESCE(s.wa_count, 0),
                    COALESCE(s.tle_count, 0),
                    COALESCE(s.mle_count, 0),
                    COALESCE(s.re_count, 0),
                    COALESCE(s.ce_count, 0),
                    COALESCE(s.other_count, 0),
                    NOW()
                FROM problem AS p
                LEFT JOIN (
                    SELECT
                        problem_id,
                        COUNT(*) FILTER (WHERE status NOT IN (5, 6, 7, 10))::INTEGER AS submission_count,
                        COUNT(*) FILTER (WHERE status = 0)::INTEGER AS ac_count,
                        COUNT(*) FILTER (WHERE status = -1)::INTEGER AS wa_count,
                        COUNT(*) FILTER (WHERE status = 1)::INTEGER AS tle_count,
                        COUNT(*) FILTER (WHERE status = 2)::INTEGER AS mle_count,
                        COUNT(*) FILTER (WHERE status = 3)::INTEGER AS re_count,
                        COUNT(*) FILTER (WHERE status = -2)::INTEGER AS ce_count,
                        COUNT(*) FILTER (WHERE status NOT IN (-2, -1, 0, 1, 2, 3, 5, 6, 7, 10))::INTEGER AS other_count
                    FROM submission
                    GROUP BY problem_id
                ) AS s ON s.problem_id = p.id
                ON CONFLICT (problem_id) DO UPDATE SET
                    submission_count = EXCLUDED.submission_count,
                    ac_count         = EXCLUDED.ac_count,
                    wa_count         = EXCLUDED.wa_count,
                    tle_count        = EXCLUDED.tle_count,
                    mle_count        = EXCLUDED.mle_count,
                    re_count         = EXCLUDED.re_count,
                    ce_count         = EXCLUDED.ce_count,
                    other_count      = EXCLUDED.other_count,
                    updated_at       = NOW()
                """
            )
            ps_rows = cur.rowcount
        pg.commit()
        results.append(
            MigrationStats(
                table="problem_statistics",
                source_rows=ps_rows,
                target_rows=ps_rows,
                elapsed_sec=time.monotonic() - t1,
                notes=["recomputed from submission via COUNT(*) FILTER"],
            )
        )
    return results


def sync_cache_epochs(pg_dsn: str) -> None:
    """Ensure all 10 global singleton scopes exist and bump all cache_epoch versions
    so any pre-existing Redis caches are invalidated after bulk migration.
    """
    log.info("Ensuring cache_epoch singleton scopes and bumping versions...")
    with open_pg(pg_dsn) as pg:
        with pg.cursor() as cur:
            for scope in CACHE_EPOCH_SINGLETON_SCOPES:
                cur.execute(
                    """
                    INSERT INTO cache_epoch (scope, entity_id, version)
                    VALUES (%s, 0, 1)
                    ON CONFLICT (scope, entity_id) DO NOTHING
                    """,
                    (scope,),
                )
            cur.execute("UPDATE cache_epoch SET version = version + 1, updated_at = NOW()")
        pg.commit()


def reset_sequences_and_analyze(pg_dsn: str) -> None:
    log.info("Resetting PostgreSQL IDENTITY/SERIAL sequences and running ANALYZE...")
    with open_pg(pg_dsn) as pg:
        with pg.cursor() as cur:
            for table, col in SEQUENCE_TABLES:
                min_next = SEQUENCE_MIN_NEXT_VALUE.get((table, col))
                if min_next is not None:
                    cur.execute(
                        f"""
                        SELECT setval(
                            pg_get_serial_sequence('{table}', '{col}'),
                            GREATEST({min_next}, COALESCE((SELECT MAX({col}) + 1 FROM {table}), {min_next})),
                            false
                        )
                        """
                    )
                else:
                    cur.execute(
                        f"""
                        SELECT setval(
                            pg_get_serial_sequence('{table}', '{col}'),
                            COALESCE((SELECT MAX({col}) FROM {table}), 1),
                            EXISTS (SELECT 1 FROM {table})
                        )
                        """
                    )
        pg.commit()

        # ANALYZE requires autocommit or separate transaction; commit is clean
        pg.autocommit = True
        with pg.cursor() as cur:
            cur.execute("ANALYZE")


def ensure_no_legacy_bindings(pg: psycopg.Connection) -> None:
    with pg.cursor() as cur:
        cur.execute("SELECT to_regclass('public.legacy_hustoj_user_binding')")
        if cur.fetchone()[0] is None:
            return
        # Serialize this check with inserts until the enclosing transaction ends.
        cur.execute("LOCK TABLE public.legacy_hustoj_user_binding IN SHARE MODE")
        cur.execute("SELECT count(*) FROM public.legacy_hustoj_user_binding")
        if cur.fetchone()[0] > 0:
            raise SystemExit("Import aborted: legacy_hustoj_user_binding contains existing bindings")


def truncate_target_tables(pg_dsn: str, include_legacy_errors: bool) -> None:
    tables = list(TRUNCATABLE_TABLES)
    if include_legacy_errors:
        tables.append("system_error_log")
    log.info(
        "Truncating %d target tables and clearing per-entity cache_epoch rows "
        "(preserving role, permission, role_permission, system_config, cache_epoch singletons, language)...",
        len(tables),
    )
    with open_pg(pg_dsn) as pg:
        ensure_no_legacy_bindings(pg)
        with pg.cursor() as cur:
            cur.execute("TRUNCATE TABLE " + ", ".join(tables))
            cur.execute("DELETE FROM cache_epoch WHERE entity_id <> 0")
        pg.commit()


# ---------------------------------------------------------------------------
# CLI Entrypoint
# ---------------------------------------------------------------------------

def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description="High-speed lossless MariaDB/MySQL -> Rhenium PostgreSQL migrator")
    p.add_argument("--mysql-host", default=os.getenv("MYSQL_HOST", "127.0.0.1"))
    p.add_argument("--mysql-port", type=int, default=int(os.getenv("MYSQL_PORT", "3306")))
    p.add_argument("--mysql-user", default=os.getenv("MYSQL_USER", "root"))
    p.add_argument("--mysql-password", default=os.getenv("MYSQL_PASSWORD", ""))
    p.add_argument("--mysql-db", default=os.getenv("MYSQL_DB", "online_judge"))
    p.add_argument(
        "--pg-dsn",
        default=os.getenv("PG_DSN", "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"),
        help="PostgreSQL connection URI",
    )
    p.add_argument(
        "--source-tz",
        default="+08:00",
        help="Timezone offset of legacy MySQL naive DATETIME columns (default: +08:00)",
    )
    p.add_argument("--workers", type=int, default=4, help="Parallel table worker count (default: 4)")
    p.add_argument(
        "--truncate",
        action="store_true",
        help="TRUNCATE target business tables before COPY (preserves RBAC & system_config & seeded languages)",
    )
    p.add_argument(
        "--include-legacy-errors",
        action="store_true",
        help="Also migrate legacy `log_error` into `system_error_log`",
    )
    p.add_argument(
        "--role-map",
        action="append",
        default=[],
        metavar="OLD_CODE=NEW_CODE",
        help="Extra role code override, repeatable (e.g. --role-map root=sysadmin)",
    )
    p.add_argument(
        "--html-max-id", type=int, default=DEFAULT_HTML_MAX_ID,
        help="Convert HTML in problem statements through this ID (default: %(default)s)",
    )
    p.add_argument("--skip-html-to-md", action="store_true", help="Skip HTML-to-Markdown statement conversion")
    p.add_argument(
        "--legacy-origin", action="append", default=[],
        help="Strip this old site origin from legacy media URLs, repeatable",
    )
    p.add_argument("--media-rename-map", metavar="FILE", help="Media JSON manifest from migrate_data_dir.sh")
    p.add_argument("--testcase-rename-map", metavar="FILE", help="Testcase JSON manifest from migrate_data_dir.sh")
    p.add_argument("--skip-media-rewrite", action="store_true", help="Skip legacy media URL replacements")
    return p.parse_args()


def main() -> int:
    args = parse_args()
    total_t0 = time.monotonic()
    src_tz = parse_tz_offset(args.source_tz)

    html_max_id = None if args.skip_html_to_md else args.html_max_id
    if args.skip_media_rewrite:
        rewrite_media: MediaRewriter = lambda text: text
    else:
        try:
            media_renames = load_json_manifest(args.media_rename_map) if args.media_rename_map else []
            rewrite_media = build_media_rewriter(args.legacy_origin, media_renames)
        except (OSError, ValueError) as exc:
            raise SystemExit(f"Invalid --media-rename-map {args.media_rename_map}: {exc}") from exc
    testcase_renames = {}
    if args.testcase_rename_map:
        testcase_renames = {
            (int(item["problem_id"]), str(item["old_name"])): str(item["new_name"])
            for item in load_json_manifest(args.testcase_rename_map)
        }

    custom_role_map: dict[str, str] = {}
    for item in args.role_map:
        if "=" not in item:
            raise SystemExit(f"Invalid --role-map '{item}', expected OLD_CODE=NEW_CODE")
        k, v = item.split("=", 1)
        custom_role_map[k.strip()] = v.strip()

    mysql_cfg = MysqlConfig(
        host=args.mysql_host,
        port=args.mysql_port,
        user=args.mysql_user,
        password=args.mysql_password,
        database=args.mysql_db,
    )

    log.info("Starting Rhenium migration (MySQL %s:%d/%s -> PostgreSQL, workers=%d, tz=%s)",
             mysql_cfg.host, mysql_cfg.port, mysql_cfg.database, args.workers, args.source_tz)

    verify_target_schema(args.pg_dsn, importing=True)

    if args.truncate:
        truncate_target_tables(args.pg_dsn, args.include_legacy_errors)

    # Phase 1: Reference lookups
    role_map = build_role_mapping(mysql_cfg, args.pg_dsn, custom_role_map)
    old_lid_to_new, lang_name_to_new = build_language_mappings(mysql_cfg, args.pg_dsn)

    # Phase 2: Parallel bulk COPY (heaviest tables queued first to minimize tail latency)
    tasks: list[tuple[str, Callable[[], Any]]] = [
        ("submission", lambda: migrate_submission(mysql_cfg, args.pg_dsn, src_tz, lang_name_to_new)),
        ("user_solved_problem", lambda: migrate_user_solved_problem(mysql_cfg, args.pg_dsn, src_tz)),
        ("contest_user", lambda: migrate_contest_user(mysql_cfg, args.pg_dsn, src_tz)),
        ("submission_case", lambda: migrate_submission_case(mysql_cfg, args.pg_dsn, src_tz)),
        ("user_account", lambda: migrate_user_account(
            mysql_cfg, args.pg_dsn, src_tz, rewrite_media=rewrite_media,
        )),
        ("login_log", lambda: migrate_login_log(mysql_cfg, args.pg_dsn, src_tz)),
        ("problem_case", lambda: migrate_problem_case(
            mysql_cfg, args.pg_dsn, src_tz, testcase_renames=testcase_renames,
        )),
        ("contest_language", lambda: migrate_contest_language(mysql_cfg, args.pg_dsn, src_tz, old_lid_to_new)),
        ("contest_problem", lambda: migrate_contest_problem(mysql_cfg, args.pg_dsn, src_tz)),
        ("problem_language", lambda: migrate_problem_language(mysql_cfg, args.pg_dsn, src_tz, old_lid_to_new)),
        ("problem", lambda: migrate_problem(
            mysql_cfg, args.pg_dsn, src_tz, html_max_id=html_max_id, rewrite_media=rewrite_media,
        )),
        ("contest", lambda: migrate_contest(
            mysql_cfg, args.pg_dsn, src_tz, rewrite_media=rewrite_media,
        )),
        ("operation_log", lambda: migrate_operation_log(mysql_cfg, args.pg_dsn, src_tz)),
        ("tag", lambda: migrate_tag(mysql_cfg, args.pg_dsn)),
        ("problem_tag", lambda: migrate_problem_tag(mysql_cfg, args.pg_dsn, src_tz)),
        ("user_role", lambda: migrate_user_role(mysql_cfg, args.pg_dsn, src_tz, role_map)),
        ("user_ip_strategy", lambda: migrate_user_ip_strategy(mysql_cfg, args.pg_dsn, src_tz)),
        ("user_ip_whitelist", lambda: migrate_user_ip_whitelist(mysql_cfg, args.pg_dsn, src_tz)),
        ("contest_collaborator", lambda: migrate_contest_collaborator(mysql_cfg, args.pg_dsn, src_tz)),
        ("contest_notification", lambda: migrate_contest_notification(
            mysql_cfg, args.pg_dsn, src_tz, rewrite_media=rewrite_media,
        )),
        ("contest_clarification", lambda: migrate_contest_clarifications(
            mysql_cfg, args.pg_dsn, src_tz, rewrite_media=rewrite_media,
        )),
        ("notice", lambda: migrate_notice(
            mysql_cfg, args.pg_dsn, src_tz, rewrite_media=rewrite_media,
        )),
        ("issue", lambda: migrate_issue(mysql_cfg, args.pg_dsn, src_tz, rewrite_media=rewrite_media)),
        ("issue_comment", lambda: migrate_issue_comment(
            mysql_cfg, args.pg_dsn, src_tz, rewrite_media=rewrite_media,
        )),
        ("issue_tag", lambda: migrate_issue_tag(mysql_cfg, args.pg_dsn)),
    ]
    if args.include_legacy_errors:
        tasks.append(("system_error_log", lambda: migrate_legacy_error_log(mysql_cfg, args.pg_dsn, src_tz)))

    all_stats: list[MigrationStats] = []
    errors: list[tuple[str, Exception]] = []

    with ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
        future_map = {pool.submit(fn): name for name, fn in tasks}
        for fut in as_completed(future_map):
            name = future_map[fut]
            try:
                res = fut.result()
                if isinstance(res, list):
                    for s in res:
                        all_stats.append(s)
                        log.info("Finished %-30s: %8d / %8d rows in %.2fs", s.table, s.target_rows, s.source_rows, s.elapsed_sec)
                else:
                    all_stats.append(res)
                    log.info("Finished %-30s: %8d / %8d rows in %.2fs", res.table, res.target_rows, res.source_rows, res.elapsed_sec)
            except Exception as exc:
                log.exception("FAILED migrating %s: %s", name, exc)
                errors.append((name, exc))

    if errors:
        log.error("Migration aborted with %d table error(s).", len(errors))
        return 1

    # Phase 3: Recompute statistics, sync cache epochs & reset sequences
    log.info("Recomputing user_statistics and problem_statistics...")
    all_stats.extend(recompute_statistics(args.pg_dsn))
    sync_cache_epochs(args.pg_dsn)
    reset_sequences_and_analyze(args.pg_dsn)

    # Phase 4: Verification Summary
    total_sec = time.monotonic() - total_t0
    all_stats.sort(key=lambda s: s.table)
    print("\n" + "=" * 96)
    print(f"{'Table':<32} {'Source':>10} {'Target':>10} {'Skipped':>8} {'Time(s)':>8}  Notes")
    print("-" * 96)
    mismatch = False
    for s in all_stats:
        if s.source_rows != s.target_rows + s.skipped_rows:
            mismatch = True
        note_str = "; ".join(s.notes)
        print(f"{s.table:<32} {s.source_rows:>10} {s.target_rows:>10} {s.skipped_rows:>8} {s.elapsed_sec:>8.2f}  {note_str}")
    print("=" * 96)
    print(f"Total elapsed: {total_sec:.2f}s | Status: {'MISMATCH DETECTED' if mismatch else 'OK (LOSSLESS)'}")
    return 1 if mismatch else 0


if __name__ == "__main__":
    raise SystemExit(main())
