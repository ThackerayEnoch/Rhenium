#!/usr/bin/env python3
"""Atomic, idempotent HTML-to-Markdown converter for legacy Rhenium problems.

Legacy DOJ stored problem statements (`description`, `input_desc`, `output_desc`,
`hint`) in HTML for problems with `id <= 2501` and in Markdown for `id > 2501`.
Rhenium's frontend renders problem statements with `markdown-it` (`html: false`)
plus KaTeX (`$...$` / `$$...$$`), so raw HTML tags would otherwise display as
escaped literal text.

This script converts HTML in `problem.(description, input_desc, output_desc, hint)`
for `id <= --max-id` (default: 2501) into clean Markdown compatible with
Rhenium's renderer:
  - Headings, paragraphs, line breaks, bold/italic/strikethrough, blockquotes,
    horizontal rules, links, images, ordered/unordered lists (including nested),
    code spans, fenced code blocks, and GFM tables.
  - `<sup>` / `<sub>` converted to KaTeX `$^{...}$` / `$_{...}$` (since
    `html: false` disallows raw `<sup>`/`<sub>` tags).
  - HTML entities decoded (`&nbsp;` -> space, `&lt;`, `&gt;`, `&le;`, etc.).
  - Unknown angle-bracket expressions (e.g. `<T>`, `a<b`) are preserved verbatim.
  - Idempotent: rows without HTML tags or entities are skipped.
  - Zero extra dependencies beyond `psycopg` (uses Python stdlib `html.parser`).
"""

from __future__ import annotations

import argparse
import html
import os
import re
import sys
from html.parser import HTMLParser
from typing import Any

try:
    import psycopg
except ImportError as exc:
    sys.exit(f"Missing dependency 'psycopg': {exc}. Run: pip install -r db/legacy-migration/requirements.txt")


KNOWN_HTML_TAGS: frozenset[str] = frozenset(
    {
        "html",
        "head",
        "body",
        "title",
        "meta",
        "style",
        "script",
        "p",
        "br",
        "hr",
        "div",
        "span",
        "font",
        "center",
        "section",
        "article",
        "header",
        "footer",
        "main",
        "aside",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "strong",
        "b",
        "em",
        "i",
        "u",
        "s",
        "del",
        "strike",
        "ins",
        "mark",
        "small",
        "big",
        "sup",
        "sub",
        "a",
        "img",
        "code",
        "pre",
        "kbd",
        "samp",
        "var",
        "tt",
        "blockquote",
        "q",
        "ul",
        "ol",
        "li",
        "dl",
        "dt",
        "dd",
        "table",
        "thead",
        "tbody",
        "tfoot",
        "tr",
        "th",
        "td",
        "caption",
        "colgroup",
        "col",
        "figure",
        "figcaption",
    }
)

SKIP_CONTENT_TAGS: frozenset[str] = frozenset({"script", "style", "head", "title"})
VOID_TAGS: frozenset[str] = frozenset({"br", "hr", "img", "meta", "col"})
BLOCK_CONTAINER_TAGS: frozenset[str] = frozenset(
    {"p", "div", "center", "section", "article", "header", "footer", "main", "aside", "figure", "figcaption"}
)

HTML_TAG_DETECT_RE = re.compile(
    r"</?(?:" + "|".join(sorted(KNOWN_HTML_TAGS)) + r")(?:\s[^<>]*)?/?>|<!--[\s\S]*?-->",
    re.IGNORECASE,
)
HTML_ENTITY_DETECT_RE = re.compile(
    r"&(?:nbsp|lt|gt|amp|quot|apos|ldquo|rdquo|lsquo|rsquo|mdash|ndash|hellip|le|ge|ne|times|div|plusmn|minus|middot|deg|infin|alpha|beta|gamma|delta|pi|sigma|omega|sum|prod|larr|rarr|harr|copy|reg|#\d+|#x[0-9a-fA-F]+);",
    re.IGNORECASE,
)
LANG_CLASS_RE = re.compile(r"(?:language|lang)-([a-zA-Z0-9_+#.-]+)")


def looks_like_html(text: str) -> bool:
    """Return True if text contains recognizable HTML tags or HTML entities."""
    return bool(HTML_TAG_DETECT_RE.search(text) or HTML_ENTITY_DETECT_RE.search(text))


def _collapse_inline_ws(text: str) -> str:
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\u00a0", " ")
    return re.sub(r"[ \t\n]+", " ", text)


def _wrap_inline_code(text: str) -> str:
    if not text:
        return ""
    max_ticks = max((len(m.group(0)) for m in re.finditer(r"`+", text)), default=0)
    fence = "`" * (max_ticks + 1)
    if text.startswith("`") or text.endswith("`") or (text.startswith(" ") and text.endswith(" ") and text.strip()):
        return f"{fence} {text} {fence}"
    return f"{fence}{text}{fence}"


def _format_delimited(text: str, marker: str) -> str:
    """Wrap text with markdown inline delimiter while moving outer whitespace outside."""
    if not text or not text.strip():
        return text
    leading = len(text) - len(text.lstrip(" \t"))
    trailing = len(text) - len(text.rstrip(" \t"))
    prefix = text[:leading]
    suffix = text[len(text) - trailing :] if trailing else ""
    core = text[leading : len(text) - trailing if trailing else len(text)]
    return f"{prefix}{marker}{core}{marker}{suffix}"


def _clean_markdown(text: str) -> str:
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\u00a0", " ")
    # Strip trailing spaces on lines except intentional Markdown two-space line breaks
    lines: list[str] = []
    for line in text.split("\n"):
        if line.endswith("  "):
            lines.append(line.rstrip(" \t") + "  ")
        else:
            lines.append(line.rstrip(" \t"))
    out = "\n".join(lines)
    # Collapse 3+ consecutive newlines into a single blank line
    out = re.sub(r"\n{3,}", "\n\n", out)
    return out.strip()


class _HtmlToMarkdownParser(HTMLParser):
    """Stateful HTML -> Markdown converter tailored for OJ problem statements."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=False)
        self._buf_stack: list[list[str]] = [[]]
        self._skip_depth: int = 0
        self._pre_depth: int = 0
        self._code_lang: str = ""
        self._list_stack: list[dict[str, Any]] = []
        self._link_href_stack: list[str] = []
        self._table_stack: list[dict[str, Any]] = []

    def _emit(self, text: str) -> None:
        if text:
            self._buf_stack[-1].append(text)

    def _push_buf(self) -> None:
        self._buf_stack.append([])

    def _pop_buf(self) -> str:
        return "".join(self._buf_stack.pop())

    def _ensure_blank_line(self) -> None:
        cur = "".join(self._buf_stack[-1])
        if not cur or not cur.strip():
            return
        if cur.endswith("\n\n"):
            return
        if cur.endswith("\n"):
            self._emit("\n")
        else:
            self._emit("\n\n")

    def _ensure_newline(self) -> None:
        cur = "".join(self._buf_stack[-1])
        if not cur or cur.endswith("\n"):
            return
        self._emit("\n")

    def _in_inline_math(self) -> bool:
        """Heuristic: check if current buffer has an unclosed single-$ math span."""
        cur = "".join(self._buf_stack[-1])
        # Remove $$...$$ blocks and escaped \$
        stripped = re.sub(r"\$\$[\s\S]*?\$\$", "", cur)
        stripped = stripped.replace(r"\$", "")
        return stripped.count("$") % 2 == 1

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        t = tag.lower()
        if t in SKIP_CONTENT_TAGS:
            self._skip_depth += 1
            return
        if self._skip_depth > 0:
            return

        if t not in KNOWN_HTML_TAGS:
            raw = self.get_starttag_text()
            if raw:
                self._emit(raw)
            return

        attr_map = {k.lower(): (v or "") for k, v in attrs}

        if t in ("h1", "h2", "h3", "h4", "h5", "h6"):
            self._ensure_blank_line()
            self._push_buf()
        elif t in BLOCK_CONTAINER_TAGS:
            if not self._list_stack and not self._table_stack:
                self._ensure_blank_line()
            self._push_buf()
        elif t == "br":
            if self._table_stack:
                self._emit(" ")
            elif self._pre_depth > 0:
                self._emit("\n")
            else:
                self._emit("  \n")
        elif t == "hr":
            self._ensure_blank_line()
            self._emit("---\n\n")
        elif t in ("strong", "b", "em", "i", "del", "s", "strike", "sup", "sub"):
            self._push_buf()
        elif t == "a":
            self._link_href_stack.append(attr_map.get("href", "").strip())
            self._push_buf()
        elif t == "img":
            src = attr_map.get("src", "").strip()
            alt = attr_map.get("alt", "").strip().replace("[", r"\[").replace("]", r"\]")
            if src:
                self._emit(f"![{alt}]({src})")
        elif t == "pre":
            self._ensure_blank_line()
            self._pre_depth += 1
            self._code_lang = ""
            m = LANG_CLASS_RE.search(attr_map.get("class", ""))
            if m:
                self._code_lang = m.group(1)
            self._push_buf()
        elif t in ("code", "kbd", "samp", "tt"):
            if self._pre_depth > 0:
                m = LANG_CLASS_RE.search(attr_map.get("class", ""))
                if m and not self._code_lang:
                    self._code_lang = m.group(1)
            else:
                self._push_buf()
        elif t == "blockquote":
            self._ensure_blank_line()
            self._push_buf()
        elif t in ("ul", "ol"):
            if not self._list_stack:
                self._ensure_blank_line()
            else:
                self._ensure_newline()
            start_num = 1
            if t == "ol":
                try:
                    start_num = int(attr_map.get("start", "1"))
                except ValueError:
                    start_num = 1
            self._list_stack.append({"type": t, "index": start_num})
        elif t == "li":
            self._push_buf()
        elif t == "table":
            self._ensure_blank_line()
            self._table_stack.append({"rows": [], "current_row": None})
        elif t == "tr":
            if self._table_stack:
                self._table_stack[-1]["current_row"] = []
        elif t in ("th", "td"):
            if self._table_stack:
                self._push_buf()

    def handle_endtag(self, tag: str) -> None:
        t = tag.lower()
        if t in SKIP_CONTENT_TAGS:
            if self._skip_depth > 0:
                self._skip_depth -= 1
            return
        if self._skip_depth > 0:
            return

        if t not in KNOWN_HTML_TAGS:
            self._emit(f"</{tag}>")
            return

        if t in VOID_TAGS:
            return

        if t in ("h1", "h2", "h3", "h4", "h5", "h6"):
            if len(self._buf_stack) > 1:
                content = _collapse_inline_ws(self._pop_buf()).strip()
                if content:
                    level = int(t[1])
                    self._emit(f"{'#' * level} {content}\n\n")
        elif t in BLOCK_CONTAINER_TAGS:
            if len(self._buf_stack) > 1:
                content = self._pop_buf().strip()
                if content:
                    if self._table_stack:
                        self._emit(content + " ")
                    elif self._list_stack:
                        self._emit(content + "\n")
                    else:
                        self._emit(content + "\n\n")
        elif t in ("strong", "b"):
            if len(self._buf_stack) > 1:
                self._emit(_format_delimited(self._pop_buf(), "**"))
        elif t in ("em", "i"):
            if len(self._buf_stack) > 1:
                self._emit(_format_delimited(self._pop_buf(), "*"))
        elif t in ("del", "s", "strike"):
            if len(self._buf_stack) > 1:
                self._emit(_format_delimited(self._pop_buf(), "~~"))
        elif t == "sup":
            if len(self._buf_stack) > 1:
                content = self._pop_buf().strip()
                if content:
                    if self._in_inline_math():
                        self._emit(f"^{{{content}}}")
                    else:
                        self._emit(f"$^{{{content}}}$")
        elif t == "sub":
            if len(self._buf_stack) > 1:
                content = self._pop_buf().strip()
                if content:
                    if self._in_inline_math():
                        self._emit(f"_{{{content}}}")
                    else:
                        self._emit(f"$_{{{content}}}$")
        elif t == "a":
            if len(self._buf_stack) > 1:
                text = self._pop_buf().strip()
                href = self._link_href_stack.pop() if self._link_href_stack else ""
                if href and not href.lower().startswith("javascript:"):
                    label = text or href
                    self._emit(f"[{label}]({href})")
                elif text:
                    self._emit(text)
        elif t == "pre":
            if self._pre_depth > 0:
                self._pre_depth -= 1
            if len(self._buf_stack) > 1:
                code = self._pop_buf().strip("\n")
                max_ticks = max((len(m.group(0)) for m in re.finditer(r"`+", code)), default=0)
                fence = "`" * max(3, max_ticks + 1)
                lang = self._code_lang
                self._code_lang = ""
                self._emit(f"{fence}{lang}\n{code}\n{fence}\n\n")
        elif t in ("code", "kbd", "samp", "tt"):
            if self._pre_depth == 0 and len(self._buf_stack) > 1:
                self._emit(_wrap_inline_code(self._pop_buf()))
        elif t == "blockquote":
            if len(self._buf_stack) > 1:
                content = _clean_markdown(self._pop_buf())
                if content:
                    quoted = "\n".join(f"> {line}" if line else ">" for line in content.split("\n"))
                    self._emit(quoted + "\n\n")
        elif t in ("ul", "ol"):
            if self._list_stack:
                self._list_stack.pop()
            if not self._list_stack:
                self._ensure_blank_line()
        elif t == "li":
            if len(self._buf_stack) > 1:
                content = self._pop_buf().strip()
                depth = max(0, len(self._list_stack) - 1)
                indent = "  " * depth
                if self._list_stack and self._list_stack[-1]["type"] == "ol":
                    idx = self._list_stack[-1]["index"]
                    self._list_stack[-1]["index"] = idx + 1
                    bullet = f"{idx}. "
                else:
                    bullet = "- "
                if content:
                    lines = content.split("\n")
                    first = f"{indent}{bullet}{lines[0]}"
                    rest = [f"{indent}  {ln}" if ln.strip() else "" for ln in lines[1:]]
                    self._emit("\n".join([first, *rest]) + "\n")
        elif t in ("th", "td"):
            if self._table_stack and len(self._buf_stack) > 1:
                cell = _collapse_inline_ws(self._pop_buf()).strip().replace("|", r"\|")
                cur_row = self._table_stack[-1]["current_row"]
                if cur_row is not None:
                    cur_row.append((cell, t == "th"))
        elif t == "tr":
            if self._table_stack:
                cur_row = self._table_stack[-1]["current_row"]
                if cur_row:
                    self._table_stack[-1]["rows"].append(cur_row)
                self._table_stack[-1]["current_row"] = None
        elif t == "table":
            if self._table_stack:
                tbl = self._table_stack.pop()
                rows: list[list[tuple[str, bool]]] = tbl["rows"]
                if rows:
                    col_count = max(len(r) for r in rows)
                    padded = [
                        [r[i][0] if i < len(r) else "" for i in range(col_count)]
                        for r in rows
                    ]
                    header = padded[0]
                    sep = ["---"] * col_count
                    md_lines = [
                        "| " + " | ".join(header) + " |",
                        "| " + " | ".join(sep) + " |",
                    ]
                    for body_row in padded[1:]:
                        md_lines.append("| " + " | ".join(body_row) + " |")
                    self._emit("\n".join(md_lines) + "\n\n")

    def handle_data(self, data: str) -> None:
        if self._skip_depth > 0 or not data:
            return
        if self._pre_depth > 0:
            self._emit(data.replace("\r\n", "\n").replace("\r", "\n"))
        else:
            self._emit(_collapse_inline_ws(data))

    def handle_entityref(self, name: str) -> None:
        if self._skip_depth > 0:
            return
        decoded = html.unescape(f"&{name};")
        if decoded == "\u00a0":
            decoded = " "
        self._emit(decoded)

    def handle_charref(self, name: str) -> None:
        if self._skip_depth > 0:
            return
        decoded = html.unescape(f"&#{name};")
        if decoded == "\u00a0":
            decoded = " "
        self._emit(decoded)

    def handle_comment(self, data: str) -> None:
        return

    def get_markdown(self) -> str:
        while len(self._buf_stack) > 1:
            tail = self._pop_buf()
            self._emit(tail)
        return _clean_markdown("".join(self._buf_stack[0]))


def html_to_markdown(raw: str | None) -> tuple[str | None, bool]:
    """Convert an HTML fragment to Markdown if it contains HTML tags/entities.

    Returns (result, changed).
    """
    if raw is None or not raw.strip():
        return raw, False
    if not looks_like_html(raw):
        return raw, False

    parser = _HtmlToMarkdownParser()
    parser.feed(raw)
    parser.close()
    converted = parser.get_markdown()
    if converted == raw:
        return raw, False
    return converted, True


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(
        description="Convert legacy HTML problem statements (id <= max-id) to Markdown in PostgreSQL"
    )
    p.add_argument(
        "--pg-dsn",
        default=os.getenv("PG_DSN", "postgresql://rhenium:rhenium@127.0.0.1:5432/rhenium"),
        help="PostgreSQL connection URI",
    )
    p.add_argument(
        "--max-id",
        type=int,
        default=2501,
        help="Maximum problem.id (inclusive) to scan for HTML content (default: 2501)",
    )
    p.add_argument(
        "--problem-id",
        type=int,
        default=None,
        help="Optional single problem.id to inspect/convert (overrides --max-id)",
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
        help="Maximum number of converted fields to preview (default: 5)",
    )
    return p.parse_args()


def main() -> int:
    args = parse_args()
    mode = "DRY-RUN" if args.dry_run else "APPLY"
    columns = ["description", "input_desc", "output_desc", "hint"]

    scope_desc = f"id = {args.problem_id}" if args.problem_id is not None else f"id <= {args.max_id}"
    print(f"=== Rhenium Problem HTML -> Markdown Converter ({mode}) ===")
    print(f"Scope  : problem WHERE {scope_desc}")
    print(f"Columns: {', '.join(columns)}\n")

    col_sql = ", ".join(columns)
    set_sql = ", ".join(f"{c} = %s" for c in columns)

    total_scanned = 0
    col_changed_counts = {c: 0 for c in columns}
    updates: list[tuple[Any, ...]] = []
    previews: list[tuple[int, str, str, str]] = []

    with psycopg.connect(args.pg_dsn, autocommit=False) as conn:
        with conn.cursor() as cur:
            if args.problem_id is not None:
                cur.execute(
                    f"SELECT id, {col_sql} FROM problem WHERE id = %s ORDER BY id ASC",
                    (args.problem_id,),
                )
            else:
                cur.execute(
                    f"SELECT id, {col_sql} FROM problem WHERE id <= %s ORDER BY id ASC",
                    (args.max_id,),
                )

            for row in cur.fetchall():
                total_scanned += 1
                pid = int(row[0])
                values = list(row[1:])
                new_values: list[str | None] = []
                row_changed = False

                for col_name, old_val in zip(columns, values):
                    new_val, changed = html_to_markdown(old_val)
                    new_values.append(new_val)
                    if changed:
                        row_changed = True
                        col_changed_counts[col_name] += 1
                        if len(previews) < max(0, args.sample_preview):
                            previews.append((pid, col_name, old_val or "", new_val or ""))

                if row_changed:
                    updates.append((*new_values, pid))

            if previews:
                print(f"Sample previews (showing {len(previews)} field conversion(s)):")
                for pid, col_name, before, after in previews:
                    b_one = before.replace("\n", "\\n")[:180]
                    a_one = after.replace("\n", "\\n")[:180]
                    print(f"  problem.id={pid} ({col_name})")
                    print(f"    BEFORE: {b_one}")
                    print(f"    AFTER : {a_one}")
                print()

            print("Per-column matched fields:")
            for col_name in columns:
                print(f"  {col_name:<16} {col_changed_counts[col_name]:>6} field(s)")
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
                        f"UPDATE problem SET {set_sql} WHERE id = %s",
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
