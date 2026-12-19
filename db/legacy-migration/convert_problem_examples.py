#!/usr/bin/env python3
"""Atomic, idempotent PostgreSQL converter for legacy problem.examples format.

Legacy DOJ stored sample inputs and outputs in two separate JSON-object columns
keyed by zero-based string indices, e.g.:
  input_examples  = '{"0": "123 456", "1": "10 20"}'
  output_examples = '{"0": "579", "1": "30"}'

When migrated verbatim into Rhenium's unified `problem.examples` JSONB array,
rows look like:
  [{"input": "{\"0\":\"123 456\"}", "output": "{\"0\":\"579\"}"}]

This script unpacks those legacy JSON-map (and legacy <input>/<output> XML tag)
entries in-place into Rhenium's standard `ProblemExampleDto[]` format:
  [{"input": "123 456", "output": "579"}, {"input": "10 20", "output": "30"}]

Safety & idempotency:
  - Only JSON objects whose keys are all non-negative integer strings (e.g. "0",
    "1", "2", ...) and whose values are scalar/null (or empty `{}`) are unpacked,
    so problems whose legitimate sample input happens to be a regular JSON object
    like {"name": "alice"} are never misclassified.
  - Keys are sorted numerically (0, 1, 2, ..., 10), not lexicographically.
  - Runs in a single PostgreSQL transaction; supports --dry-run preview.
  - Safe to run multiple times (already-converted rows are skipped).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from typing import Any

try:
    import psycopg
except ImportError as exc:
    sys.exit(f"Missing dependency 'psycopg': {exc}. Run: pip install -r db/legacy-migration/requirements.txt")


EXAMPLE_INPUT_RE = re.compile(r"<input>(.*?)</input>", re.DOTALL | re.IGNORECASE)
EXAMPLE_OUTPUT_RE = re.compile(r"<output>(.*?)</output>", re.DOTALL | re.IGNORECASE)


def _scalar_to_str(val: Any) -> str:
    if val is None:
        return ""
    if isinstance(val, str):
        return val
    if isinstance(val, bool):
        return "true" if val else "false"
    return str(val)


def parse_indexed_json_map(raw: str) -> dict[str, str] | None:
    """Parse a legacy indexed JSON object like '{"0": "1 2", "1": "3 4"}' or '{}'.

    Returns None if `raw` is not a valid JSON object with purely non-negative
    integer string keys and scalar/null values.
    """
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
        result[k] = _scalar_to_str(v)
    return result


def unpack_pair(in_s: str, out_s: str) -> tuple[list[dict[str, str]], bool]:
    """Unpack a single (input, output) pair.

    Returns (new_pairs, changed).
    """
    in_map = parse_indexed_json_map(in_s)
    out_map = parse_indexed_json_map(out_s)

    if in_map is not None or out_map is not None:
        if in_map is not None and out_map is not None:
            keys = sorted(set(in_map.keys()) | set(out_map.keys()), key=int)
            if not keys:
                return [], True
            return (
                [{"input": in_map.get(k, ""), "output": out_map.get(k, "")} for k in keys],
                True,
            )

        if in_map is not None:
            keys = sorted(in_map.keys(), key=int)
            if not keys:
                if not out_s.strip():
                    return [], True
                return [{"input": "", "output": out_s}], True
            pairs = [
                {"input": in_map[k], "output": out_s if idx == 0 else ""}
                for idx, k in enumerate(keys)
            ]
            return pairs, True

        assert out_map is not None
        keys = sorted(out_map.keys(), key=int)
        if not keys:
            if not in_s.strip():
                return [], True
            return [{"input": in_s, "output": ""}], True
        pairs = [
            {"input": in_s if idx == 0 else "", "output": out_map[k]}
            for idx, k in enumerate(keys)
        ]
        return pairs, True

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
        return pairs, True

    return [{"input": in_s, "output": out_s}], False


def convert_examples_value(examples: Any) -> tuple[list[dict[str, str]], bool]:
    """Convert a PostgreSQL `problem.examples` JSONB value to normalized list.

    Returns (converted_list, changed).
    """
    if examples is None:
        return [], False

    if isinstance(examples, str):
        try:
            examples = json.loads(examples)
        except (ValueError, TypeError):
            return [], False

    if not isinstance(examples, list):
        return [], False

    new_items: list[dict[str, str]] = []
    changed = False

    for item in examples:
        if not isinstance(item, dict):
            continue
        raw_in = item.get("input", "")
        raw_out = item.get("output", "")
        in_s = _scalar_to_str(raw_in)
        out_s = _scalar_to_str(raw_out)
        unpacked, item_changed = unpack_pair(in_s, out_s)
        if item_changed:
            changed = True
        new_items.extend(unpacked)

    return new_items, changed


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(
        description="Convert legacy indexed JSON problem.examples in PostgreSQL to Rhenium format"
    )
    p.add_argument(
        "--pg-dsn",
        default=os.getenv("PG_DSN", "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"),
        help="PostgreSQL connection URI",
    )
    p.add_argument(
        "--dry-run",
        action="store_true",
        help="Preview matching rows and sample conversions without modifying the database",
    )
    p.add_argument(
        "--sample-preview",
        type=int,
        default=5,
        help="Maximum number of converted problem examples to preview in output (default: 5)",
    )
    return p.parse_args()


def main() -> int:
    args = parse_args()
    mode = "DRY-RUN" if args.dry_run else "APPLY"
    print(f"=== Rhenium problem.examples Converter ({mode}) ===\n")

    total_scanned = 0
    updates: list[tuple[str, int]] = []
    previews: list[tuple[int, Any, list[dict[str, str]]]] = []

    with psycopg.connect(args.pg_dsn, autocommit=False) as conn:
        with conn.cursor() as cur:
            cur.execute("SELECT id, examples FROM problem ORDER BY id ASC")
            for pid, examples in cur.fetchall():
                total_scanned += 1
                converted, changed = convert_examples_value(examples)
                if not changed:
                    continue
                updates.append((json.dumps(converted, ensure_ascii=False), int(pid)))
                if len(previews) < max(0, args.sample_preview):
                    previews.append((int(pid), examples, converted))

            if previews:
                print(f"Sample previews (showing {len(previews)} of {len(updates)}):")
                for pid, before, after in previews:
                    print(f"  problem.id={pid}")
                    print(f"    BEFORE: {json.dumps(before, ensure_ascii=False)[:200]}")
                    print(f"    AFTER : {json.dumps(after, ensure_ascii=False)[:200]}")
                print()

            if args.dry_run:
                conn.rollback()
                print(
                    f"[dry-run] Scanned {total_scanned} problem(s); "
                    f"{len(updates)} row(s) would be updated (no changes committed)."
                )
            else:
                if updates:
                    cur.executemany(
                        "UPDATE problem SET examples = %s::jsonb WHERE id = %s",
                        updates,
                    )
                conn.commit()
                print(
                    f"Scanned {total_scanned} problem(s); "
                    f"committed updates for {len(updates)} row(s)."
                )

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
