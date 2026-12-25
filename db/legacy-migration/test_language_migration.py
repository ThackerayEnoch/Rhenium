import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import ExitStack, nullcontext, redirect_stdout
from datetime import timezone
from functools import cmp_to_key
from io import StringIO
from pathlib import Path
from unittest.mock import MagicMock, patch
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))

import migrate_mysql_to_pg as migration
import repair_language_history as repair


SOURCE_SQL = """
CREATE TABLE `language` (id INT PRIMARY KEY, name VARCHAR(64), description TEXT,
    compile_command TEXT, code_template TEXT, is_spj BOOLEAN, oj VARCHAR(32), seq INT);
INSERT INTO `language` (id, name, oj) VALUES
    (1, 'C++', 'ME'), (2, 'C++ With O2', 'ME'), (3, 'C With O2', 'ME'),
    (4, 'C++ 17', 'ME'), (5, 'C++ 20 With O2', 'ME');
CREATE TABLE `judge` (submit_id INT PRIMARY KEY, p_id INT, u_id INT, cid INT DEFAULT 0,
    language VARCHAR(64), status INT DEFAULT 0, code TEXT, time INT DEFAULT 0, memory INT DEFAULT 0,
    error_message TEXT, judger TEXT, ip TEXT, create_time DATETIME, update_time DATETIME);
INSERT INTO `judge` (submit_id, p_id, u_id, language, code) VALUES
    (1, 1000, 42, 'C++', 'source'), (2, 1000, 42, 'C++ With O2', 'source'),
    (3, 1000, 42, 'C With O2', 'source'), (4, 1000, 42, 'Unknown', 'source'),
    (5, 1000, 42, 'C++ 17', 'source'), (6, 1000, 42, 'C++', 'changed source'),
    (8, 1004, 42, 'C++ 20 With O2', 'source');
CREATE TABLE `problem` (
    id INT PRIMARY KEY, display_id VARCHAR(32), title VARCHAR(128), spj_language VARCHAR(16),
    judge_mode VARCHAR(16) DEFAULT 'spj', judge_case_mode VARCHAR(16),
    time_limit INT, memory_limit INT, stack_limit INT, description TEXT, input TEXT,
    output TEXT, input_examples TEXT, output_examples TEXT, hint TEXT, auth INT,
    code_share BOOLEAN, spj_code TEXT, is_remove_end_blank BOOLEAN, open_case_result BOOLEAN,
    created_user INT, modified_user INT, create_time DATETIME, update_time DATETIME
);
INSERT INTO `problem` (id, display_id, title, spj_language) VALUES
    (1000, 'P1000', 'Fixture problem', 'C++WithO2'), (1001, 'OTHER', 'Other problem', NULL),
    (1002, 'P1002', 'SPJ-only O2', 'c++20witho2'), (1003, 'P1003', 'O2 and C link', 'C++ 20 With O2'),
    (1004, 'P1004', 'Native C++ 20', 'C++20'), (1006, 'OTHER6', 'Other problem 6', 'C++ 20 With O2'),
    (1007, 'P1007', 'Conflicting language', 'C++ 17 With O2'), (1008, 'P1008', 'Blank checker', NULL);
CREATE TABLE `contest` (id INT PRIMARY KEY, title VARCHAR(128));
INSERT INTO `contest` VALUES (101, 'Fixture contest'), (102, 'Other contest');
CREATE TABLE `problem_language` (id INT PRIMARY KEY, pid INT, lid INT, create_time DATETIME);
INSERT INTO `problem_language` VALUES
    (1, 1000, 1, '2025-01-01 00:00:00'), (2, 1000, 2, '2025-01-02 00:00:00'),
    (3, 1001, 1, '2025-01-01 00:00:00'), (4, 1000, 4, '2025-01-03 00:00:00'),
    (5, 1003, 3, '2025-01-01 00:00:00'), (6, 1004, 5, '2025-01-01 00:00:00');
CREATE TABLE `contest_language` (id INT PRIMARY KEY, contest_id INT, language_id INT, create_time DATETIME);
INSERT INTO `contest_language` VALUES
    (1, 101, 3, '2025-01-01 00:00:00'), (2, 102, 3, '2025-01-01 00:00:00');
"""

HISTORY_SQL = """
INSERT INTO problem (id, display_id, title, spj_language)
VALUES (1000, 'P1000', 'Fixture problem', 'C++ 17'), (1001, 'P1001', 'PG title', NULL),
       (1002, 'P1002', 'SPJ-only O2', 'C++ 20'), (1003, 'P1003', 'O2 and C link', 'C++ 20'),
       (1004, 'P1004', 'Native C++ 20', 'C++ 20'), (1005, 'P1005', 'Missing source', 'C++ 20'),
       (1006, 'P1006', 'PG title 6', 'C++ 20'), (1007, 'P1007', 'Conflicting language', 'C++ 20'),
       (1008, 'P1008', 'Blank checker', 'C++ 20');
INSERT INTO contest (id, creator_id, title, start_time, end_time)
VALUES (101, 42, 'Fixture contest', now(), now()), (102, 42, 'PG title', now(), now());
INSERT INTO problem_language (problem_id, language_id, created_at)
SELECT p.id, l.id, '2025-01-01T00:00:00Z' FROM problem p, language l
WHERE (p.id IN (1000, 1001) AND l.name = 'C++ 17')
   OR (p.id = 1003 AND l.name = 'C 11') OR (p.id = 1004 AND l.name = 'C++ 20');
INSERT INTO contest_language (contest_id, language_id, created_at)
SELECT c.id, l.id, '2025-01-01T00:00:00Z' FROM contest c, language l WHERE l.name = 'C 11';
INSERT INTO language (name, is_enabled) VALUES ('Unknown', FALSE);
INSERT INTO submission (id, problem_id, user_id, language_id, code, status, client_ip)
SELECT s.id, 1000, 42, l.id, 'source', 0, '127.0.0.1'
FROM (VALUES (1, 'C++ 17'), (2, 'C++ 17'), (3, 'C 11'), (4, 'Unknown'),
             (5, 'C++ 17'), (6, 'C++ 17'), (7, 'C++ 17')) s(id, name)
JOIN language l ON l.name = s.name;
INSERT INTO submission (id, problem_id, user_id, language_id, code, status, client_ip)
SELECT 8, 1004, 42, id, 'source', 0, '127.0.0.1' FROM language WHERE name = 'C++ 20';
SELECT setval(pg_get_serial_sequence('problem', 'id'), (SELECT max(id) FROM problem));
SELECT setval(pg_get_serial_sequence('submission', 'id'), (SELECT max(id) FROM submission));
"""


class ImportLanguageTest(unittest.TestCase):
    def test_problem_visibility_defaults_to_hidden_for_legacy_auth(self):
        mysql = MagicMock()
        source = mysql.cursor.return_value.__enter__.return_value
        rows = [[None] * 24 for _ in range(5)]
        for pid, (row, auth) in enumerate(zip(rows, [0, 1, 2, 3, None]), start=1):
            row[0], row[14] = pid, auth
        source.__iter__.return_value = iter(rows)

        def verify_copy(_pg, table, columns, copied_rows, **_):
            self.assertEqual(table, "problem")
            index = columns.index("visibility")
            actual = [row[index] for row in copied_rows]
            self.assertEqual(actual, [2, 1, 2, 2, 2])
            return len(actual)

        with (
            patch.object(migration, "open_mysql", return_value=nullcontext(mysql)),
            patch.object(migration, "open_pg", return_value=nullcontext(None)),
            patch.object(migration, "copy_rows", side_effect=verify_copy) as copy,
        ):
            migration.migrate_problem(MagicMock(), "unused", timezone.utc)
        self.assertEqual(copy.call_count, 1)

    def test_canonical_aliases_and_spj_agree(self):
        cases = {
            "C++": "C++ 11",
            "C++ With O2": "C++ 11 With O2",
            "\tC++11WITHO2 ": "C++ 11 With O2",
            "C++14": "C++ 17",
            "c++17\tWITH  O2": "C++ 17 With O2",
            "c++20": "C++ 20",
            "C++20WITHO2": "C++ 20 With O2",
            "C": "C 11",
            " c11witho2 ": "C 11 With O2",
            "Python3": "Python 3",
            "JAVA  17": "Java 17",
            " rust ": "Rust",
            "Golang": "Go",
        }
        for raw, canonical in cases.items():
            with self.subTest(raw=raw):
                key = migration.normalize_lang_key(raw)
                self.assertEqual(migration.DEFAULT_LANG_NAME_ALIASES.get(key), canonical)
                if canonical.startswith("C++ "):
                    self.assertEqual(migration.normalize_spj_language(raw)[0], canonical)
        self.assertNotIn("unknown", migration.DEFAULT_LANG_NAME_ALIASES)
        self.assertEqual(migration.normalize_spj_language("Unknown"), ("Unknown", False))


class TargetSchemaTest(unittest.TestCase):
    def test_visibility_constraint_required_by_preflight(self):
        for has_constraint in (True, False):
            with self.subTest(has_constraint=has_constraint):
                pg = MagicMock()
                cursor = pg.cursor.return_value.__enter__.return_value
                cursor.fetchone.return_value = (has_constraint,)
                cursor.fetchall.side_effect = [
                    migration.REQUIRED_SCHEMA_COLUMNS + (("legacy_hustoj_user_binding", "legacy_user_id"),),
                    [
                        ("site.basic", {}),
                        ("auth.policy", {"allow_legacy_login": False}),
                        ("home.banners", {"items": []}),
                        ("site.features", {}),
                    ],
                    list(migration.REQUIRED_RBAC_GRANTS_0014),
                    [(name, i) for i, name in enumerate(sorted(migration.CANONICAL_LANGUAGES), 1)],
                ]
                with patch.object(migration, "open_pg", return_value=nullcontext(pg)):
                    if has_constraint:
                        with patch.object(migration.log, "warning") as warn:
                            migration.verify_target_schema("unused")
                            warn.assert_not_called()
                    else:
                        with self.assertRaisesRegex(
                            RuntimeError, r"public\.problem constraint chk_problem_visibility.*0001\.\.0014",
                        ):
                            migration.verify_target_schema("unused")

                queries = [call.args[0] for call in cursor.execute.call_args_list]
                self.assertIn("FROM pg_constraint", queries[1])
                self.assertIn("'public.problem'::regclass", queries[1])
                self.assertIn("'chk_problem_visibility'", queries[1])
                self.assertEqual(len(queries), 5 if has_constraint else 2)

    def test_preflight_warns_when_0013_or_0014_artifacts_missing(self):
        pg = MagicMock()
        cursor = pg.cursor.return_value.__enter__.return_value
        cursor.fetchone.return_value = (True,)
        cursor.fetchall.side_effect = [
            migration.REQUIRED_SCHEMA_COLUMNS,
            [
                ("site.basic", {}),
                ("auth.policy", {"allow_register": True}),
                ("home.banners", {"items": []}),
                ("site.features", {}),
            ],
            [],
            [(name, i) for i, name in enumerate(sorted(migration.CANONICAL_LANGUAGES), 1)],
        ]
        with (
            patch.object(migration, "open_pg", return_value=nullcontext(pg)),
            patch.object(migration.log, "warning") as warn,
        ):
            migration.verify_target_schema("unused")
        messages = [call.args[0] for call in warn.call_args_list]
        self.assertTrue(any("legacy_hustoj_user_binding" in msg for msg in messages))
        self.assertTrue(any("allow_legacy_login" in msg for msg in messages))
        self.assertTrue(any("migration 0014" in msg for msg in messages))


class TestcaseMigrationTest(unittest.TestCase):
    def test_natural_cmp_uses_utf8_bytes_and_unbounded_ascii_digit_runs(self):
        names = [
            "1.in", "01.in", "2.in", "10.in", "10000000000000000000001.in", "10000000000000000000002.in",
            "case2.in", "case2part2.in", "case2part10.in", "case10.in", "case２.in",
        ]
        self.assertEqual(sorted(reversed(names), key=cmp_to_key(migration.natural_cmp)), names)
        self.assertEqual(migration.natural_cmp("case02.in", "case02.in"), 0)
        self.assertLess(migration.natural_cmp("0", "00"), 0)
        self.assertLess(migration.natural_cmp("case", "case2"), 0)
        self.assertGreater(migration.natural_cmp("casea2", "case2"), 0)

    def test_problem_cases_are_sorted_with_file_and_id_ties_and_streamed_per_problem(self):
        cases = [
            (1, 5, "10.in", "10.out"), (2, 5, "01.in", "01.out"),
            (3, 5, "2.in", "2.out"), (4, 5, "1.in", "z.out"),
            (5, 5, "1", "z.out"), (6, 5, "1.in", "a.out"), (7, 5, "1.in", "a.out"),
            (8, 6, "case10.in", "case10.out"), (9, 6, "case2.in", "case2.out"),
            (10, 7, "1.in", "1.out"),
        ]
        read_ids = []

        def source_rows():
            for row in cases:
                read_ids.append(row[0])
                yield (*row, int(row[0] == 4), None, None)

        mysql = MagicMock()
        source = mysql.cursor.return_value.__enter__.return_value
        source.__iter__.return_value = source_rows()

        def verify_copy(_pg, table, columns, copied_rows, **_):
            self.assertEqual(table, "problem_case")
            first = next(copied_rows)
            self.assertEqual(read_ids, list(range(1, 9)))
            fields = ("id", "problem_id", "sort_order")
            actual = [tuple(row[columns.index(f)] for f in fields) for row in (first, *copied_rows)]
            self.assertEqual(actual, [
                (5, 5, 0), (6, 5, 1), (7, 5, 2), (4, 5, 3), (2, 5, 4), (3, 5, 5), (1, 5, 6),
                (9, 6, 0), (8, 6, 1), (10, 7, 0),
            ])
            return len(actual)

        with (
            patch.object(migration, "open_mysql", return_value=nullcontext(mysql)) as open_mysql,
            patch.object(migration, "open_pg", return_value=nullcontext(None)),
            patch.object(migration, "copy_rows", side_effect=verify_copy),
        ):
            cfg = MagicMock()
            stats = migration.migrate_problem_case(cfg, "unused", timezone.utc)
        open_mysql.assert_called_once_with(cfg, streaming=True)
        self.assertIn("ORDER BY pid ASC, id ASC", source.execute.call_args.args[0])
        self.assertEqual((stats.source_rows, stats.target_rows), (10, 10))


class ImportContentTest(unittest.TestCase):
    def run_import(self, sources, *args):
        copied = {}

        def open_mysql(*_args, **_kwargs):
            mysql = MagicMock()
            cursor = mysql.cursor.return_value.__enter__.return_value

            def select(query):
                table = query.split("FROM `", 1)[1].split("`", 1)[0]
                rows = sources.get(table, [])
                cursor.__iter__.return_value = iter(rows)
                cursor.fetchall.return_value = rows

            cursor.execute.side_effect = select
            return nullcontext(mysql)

        def copy_rows(_pg, table, columns, rows, **_kwargs):
            copied[table] = [dict(zip(columns, row)) for row in rows]
            return len(copied[table])

        active = {
            "migrate_problem", "migrate_problem_case", "migrate_user_account", "migrate_contest",
            "migrate_contest_notification", "migrate_contest_clarifications", "migrate_notice",
            "migrate_issue", "migrate_issue_comment",
        }
        output = StringIO()
        with ExitStack() as stack:
            for name in vars(migration):
                if name.startswith("migrate_") and name not in active:
                    stack.enter_context(patch.object(
                        migration, name, return_value=migration.MigrationStats(name.removeprefix("migrate_")),
                    ))
            stack.enter_context(patch.multiple(
                migration,
                open_mysql=open_mysql,
                open_pg=MagicMock(return_value=nullcontext(None)),
                copy_rows=copy_rows,
                verify_target_schema=MagicMock(),
                build_role_mapping=MagicMock(return_value={}),
                build_language_mappings=MagicMock(return_value=({}, {})),
                recompute_statistics=MagicMock(return_value=[]),
                sync_cache_epochs=MagicMock(),
                reset_sequences_and_analyze=MagicMock(),
            ))
            stack.enter_context(patch.object(sys, "argv", ["migrate_mysql_to_pg.py", "--workers", "1", *args]))
            stack.enter_context(redirect_stdout(output))
            stack.enter_context(self.assertLogs(migration.log, level="INFO"))
            self.assertEqual(migration.main(), 0)
        return copied, output.getvalue()

    @staticmethod
    def problem(pid, description):
        row = [None] * 24
        row[0] = pid
        row[8:11] = [description, "<p>Input</p>", "<p>Output</p>"]
        row[13] = "<strong>Hint</strong>"
        return row

    def test_default_html_boundary_and_media_rewrite(self):
        html = '<p><img src="/api/p/problem/upload/p.png" alt="Diagram"></p>'
        copied, summary = self.run_import({"problem": [self.problem(pid, html) for pid in (2501, 2502)]})
        old, newer = copied["problem"]
        self.assertEqual(old["description"], "![Diagram](/api/uploads/problem/p.png)")
        self.assertEqual((old["input_desc"], old["output_desc"], old["hint"]), ("Input", "Output", "**Hint**"))
        self.assertEqual(newer["description"], html.replace("/api/p/problem/upload/", "/api/uploads/problem/"))
        self.assertEqual(newer["hint"], "<strong>Hint</strong>")
        self.assertIn("4 problem statement field(s) converted from HTML to Markdown", summary)

    def test_cli_skip_flags_and_custom_html_limit(self):
        url = "/api/p/problem/upload/p.png"
        html = f'<p><img src="{url}"></p>'
        sources = {"problem": [self.problem(2501, html)]}
        copied, summary = self.run_import(sources, "--skip-html-to-md")
        self.assertEqual(copied["problem"][0]["description"], html.replace("/api/p/problem/upload/", "/api/uploads/problem/"))
        self.assertNotIn("converted from HTML", summary)
        copied, _ = self.run_import(sources, "--skip-media-rewrite")
        self.assertEqual(copied["problem"][0]["description"], f"![]({url})")
        copied, summary = self.run_import(sources, "--html-max-id", "2500")
        self.assertTrue(copied["problem"][0]["description"].startswith("<p><img"))
        self.assertIn("0 problem statement field(s) converted from HTML to Markdown", summary)

    def test_cli_applies_media_options_to_all_target_tables_and_renames_cases_before_sorting(self):
        first_origin = "https://old.example"
        second_origin = "https://other.example"
        issue = f"{first_origin}/api/u/issue/upload/img.png"
        contest = f"{second_origin}/api/c/contest/upload/img.png"
        avatar = f"{first_origin}/api/p/problem/upload/avatar.png"
        sources = {
            "problem": [self.problem(1, f'<p><img src="{issue}" alt="Issue"></p>')],
            "problem_case": [
                (1, 1, "old.in", "old.out", 0, None, None),
                (2, 1, "2.in", "2.out", 1, None, None),
                (3, 2, "old.in", "old.out", None, None, None),
            ],
            "user_info": [(1, None, None, None, None, None, None, None, None, avatar, *([None] * 8))],
            "contest": [(1, 1, None, contest, *([None] * 10))],
            "contest_notifications": [(1, 1, 1, None, contest, None)],
            "contest_clarification": [(1, None, 1, 1, False, False, contest, None)],
            "notices": [(1, None, issue, 1, None, None, None, None)],
            "issues": [(1, 1, None, issue, None, None, None, None, None)],
            "comments": [(1, 1, 1, issue, None, None)],
        }
        with tempfile.TemporaryDirectory() as tmp:
            media_map = Path(tmp) / "media.json"
            media_map.write_text(json.dumps([
                {"category": "issue", "old_name": "img.png", "new_name": "img.webp"},
            ]), encoding="utf-8")
            testcase_map = Path(tmp) / "testcases.json"
            testcase_map.write_text(json.dumps([
                {"problem_id": 1, "old_name": "old.in", "new_name": "1.in"},
                {"problem_id": 1, "old_name": "old.out", "new_name": "1.out"},
            ]), encoding="utf-8")
            copied, _ = self.run_import(
                sources, "--legacy-origin", first_origin, "--legacy-origin", second_origin + "/",
                "--media-rename-map", str(media_map), "--testcase-rename-map", str(testcase_map),
            )
            skipped, _ = self.run_import(
                sources, "--skip-media-rewrite", "--legacy-origin", first_origin,
                "--media-rename-map", str(media_map), "--testcase-rename-map", str(testcase_map),
            )

        self.assertEqual(copied["problem"][0]["description"], "![Issue](/api/uploads/issue/img.webp)")
        self.assertEqual(copied["user_account"][0]["avatar_url"], "/api/uploads/problem/avatar.png")
        self.assertEqual(copied["contest"][0]["description"], "/api/uploads/contest/img.png")
        self.assertEqual(copied["issue"][0]["description"], "/api/uploads/issue/img.webp")
        for table in ("notice", "issue_comment"):
            self.assertEqual(copied[table][0]["content"], "/api/uploads/issue/img.webp")
        for table in ("contest_notification", "contest_clarification_message"):
            self.assertEqual(copied[table][0]["content"], "/api/uploads/contest/img.png")
        self.assertEqual(skipped["notice"][0]["content"], issue)
        columns = ("id", "input_file", "output_file", "sort_order", "is_enabled")
        expected_cases = [
            (1, "1.in", "1.out", 0, True),
            (2, "2.in", "2.out", 1, False),
            (3, "old.in", "old.out", 0, True),
        ]
        for result in (copied, skipped):
            self.assertEqual([tuple(row[col] for col in columns) for row in result["problem_case"]], expected_cases)

    def test_media_renames_match_landed_files_once_independent_of_manifest_order(self):
        png, webp, jpeg = b"\x89PNG\r\n\x1a\n", b"RIFF\x00\x00\x00\x00WEBP", b"\xff\xd8\xff"
        files = {
            "upload/problem/p.jpg": png,
            "upload/problem/p.png": webp,
            "upload/problem/a": png,
            "upload/problem/a b.jpg": png + b"space",
            "upload/problem/diagram(1).png": png + b"parentheses",
            "upload/problem/abc.jpg": jpeg,
            "upload/problem/a.jpg": webp,
            "upload/problem/space name.png": png,
            "upload/contest/a.jpg": jpeg,
            "upload/contest/a": png,
            "issue/file/a.jpg": jpeg,
            "judge/testcase/problem_2502/case 1.in": b"input",
            "judge/testcase/problem_2502/case 1.out": b"output",
        }
        with tempfile.TemporaryDirectory() as tmp:
            source, target = Path(tmp) / "legacy", Path(tmp) / "rhenium"
            for name, contents in files.items():
                path = source / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(contents)
            command = [
                "bash", str(Path(migration.__file__).with_name("migrate_data_dir.sh")),
                "--source-dir", str(source), "--target-dir", str(target),
            ]
            result = subprocess.run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

            media_map = target / "tmp" / "media_rename_map.json"
            testcase_map = target / "tmp" / "testcase_rename_map.json"
            manifest = json.loads(media_map.read_text(encoding="utf-8"))
            problem_names = {row["old_name"]: row["new_name"] for row in manifest if row["category"] == "problem"}
            self.assertEqual((problem_names["p.jpg"], problem_names["p.png"], problem_names["a"]),
                             ("p.png", "p.webp", "a.png"))
            self.assertEqual(
                (problem_names["a b.jpg"], problem_names["diagram(1).png"]),
                ("a_b_c8687a08.png", "diagram_1_2d45776d.png"),
            )
            space = "/api/uploads/problem/" + problem_names["a b.jpg"]
            diagram = "/api/uploads/problem/" + problem_names["diagram(1).png"]
            old_space = "/api/p/problem/upload/a b.jpg"
            old_diagram = "/api/p/problem/upload/diagram(1).png"
            old_unlisted = "/api/c/contest/upload/a b.jpg"
            unlisted = "/api/uploads/contest/a b.jpg"
            self.assertEqual(
                [(row["old_name"], row["new_name"]) for row in manifest if row["category"] == "contest"],
                [("a", "a.png")],
            )
            links = [
                ("/api/p/problem/upload/p.jpg?v=1#top", "/api/uploads/problem/p.png?v=1#top", "upload/problem/p.jpg"),
                ("https://old.example/api/p/problem/upload/p.jpg?w=200#sec",
                 "/api/uploads/problem/p.png?w=200#sec", "upload/problem/p.jpg"),
                ("/api/uploads/problem/p.png", "/api/uploads/problem/p.webp", "upload/problem/p.png"),
                ("/api/p/problem/upload/a", "/api/uploads/problem/a.png", "upload/problem/a"),
                ("/api/p/problem/upload/abc.jpg", "/api/uploads/problem/abc.jpg", "upload/problem/abc.jpg"),
                ("/api/uploads/problem/a.jpg", "/api/uploads/problem/a.webp", "upload/problem/a.jpg"),
                ("/api/p/problem/upload/space%20name.png", "/api/uploads/problem/" + problem_names["space name.png"],
                 "upload/problem/space name.png"),
                ("https://old.example/api/p/problem/upload/api/c/contest/upload/a.jpg",
                 "/api/uploads/contest/a.jpg", "upload/contest/a.jpg"),
                ("https://issue.example/api/u/issue/upload/a.jpg?next=/api/p/problem/upload/p.jpg#issue",
                 "/api/uploads/issue/a.jpg?next=/api/p/problem/upload/p.jpg#issue", "issue/file/a.jpg"),
            ]
            markdown = (
                ' | ![chart]({diagram}) | ![space]({space})'
                ' | [angle](<{space}?w=2#detail> "view /api/p/problem/upload/a (original)")'
                ' | [plain]({diagram}?v=(1)#top (title)) (after link) and trailing text.'
            )
            original = "Before " + " | ".join(f"[image]({old})" for old, _, _ in links)
            original += markdown.format(diagram=old_diagram, space=old_space)
            expected = "Before " + " | ".join(f"[image]({new})" for _, new, _ in links)
            expected += markdown.format(diagram=diagram, space=space)
            html = (
                '<p><img src="{space}"> | <img src=\'{diagram}?v=2#top\'>'
                ' | <img SRC="{short}"> | <a href=\'{unlisted}\'>unlisted</a>'
                ' | <a HREF="{chain}?q=6#fig">first rename</a></p>'
            )
            html_input = html.format(
                space=old_space, diagram=old_diagram, short="/api/p/problem/upload/a",
                unlisted=old_unlisted, chain="/api/p/problem/upload/p.jpg",
            )
            rewritten_html = html.format(
                space=space, diagram=diagram, short="/api/uploads/problem/a.png",
                unlisted=unlisted, chain="/api/uploads/problem/p.png",
            )
            converted_html = (
                f"![]({space}) | ![]({diagram}?v=2#top) | ![](/api/uploads/problem/a.png)"
                f" | [unlisted]({unlisted}) | [first rename](/api/uploads/problem/p.png?q=6#fig)"
            )
            bare = (
                f"Chart {old_diagram}. Then {old_space}?next=/api/p/problem/upload/p.jpg#detail"
                f" and {old_unlisted}; after punctuation ({old_diagram}). {old_diagram}。后文"
                " /api/c/contest/upload/a (unlisted).jpg"
            )
            rewritten_bare = (
                f"Chart {diagram}. Then {space}?next=/api/p/problem/upload/p.jpg#detail"
                f" and {unlisted}; after punctuation ({diagram}). {diagram}。后文"
                " /api/uploads/contest/a (unlisted).jpg"
            )
            sources = {
                "problem": [self.problem(2501, html_input), self.problem(2502, original)],
                "problem_case": [(1, 2502, "case 1.in", "case 1.out", 0, None, None)],
                "notices": [(1, None, bare, 1, None, None, None, None)],
            }
            args = [
                "--media-rename-map", str(media_map), "--testcase-rename-map", str(testcase_map),
                "--legacy-origin", "https://old.example",
                "--legacy-origin", "https://old.example/api/p/problem/upload/",
                "--legacy-origin", "https://issue.example",
            ]
            for order in (manifest, manifest[::-1]):
                with self.subTest(first_entry=order[0]):
                    media_map.write_text(json.dumps(order), encoding="utf-8")
                    copied, _ = self.run_import(sources, *args)
                    self.assertEqual(
                        [row["description"] for row in copied["problem"]], [converted_html, expected],
                    )
                    self.assertEqual(copied["notice"][0]["content"], rewritten_bare)
                    landed_links = [(new, original_file) for _, new, original_file in links]
                    landed_links += [(space, "upload/problem/a b.jpg"), (diagram, "upload/problem/diagram(1).png")]
                    for url, original_file in landed_links:
                        landed = target / "upload" / urlsplit(url).path.removeprefix("/api/uploads/")
                        self.assertEqual(landed.read_bytes(), files[original_file], url)

            skipped, _ = self.run_import(sources, *args, "--skip-media-rewrite")
            self.assertEqual(
                skipped["problem"][0]["description"],
                f"![]({old_space}) | ![]({old_diagram}?v=2#top) | ![](/api/p/problem/upload/a)"
                f" | [unlisted]({old_unlisted}) | [first rename](/api/p/problem/upload/p.jpg?q=6#fig)",
            )
            self.assertEqual(skipped["problem"][1]["description"], original)
            self.assertEqual(skipped["notice"][0]["content"], bare)
            raw_html, _ = self.run_import(sources, *args, "--skip-html-to-md")
            self.assertEqual(raw_html["problem"][0]["description"], rewritten_html)
            testcase_names = {
                row["old_name"]: row["new_name"] for row in json.loads(testcase_map.read_text(encoding="utf-8"))
            }
            for result in (copied, skipped):
                case = result["problem_case"][0]
                for column, old in (("input_file", "case 1.in"), ("output_file", "case 1.out")):
                    landed = Path("judge/testcase/problem_2502") / case[column]
                    self.assertEqual(case[column], testcase_names[old])
                    self.assertEqual((target / landed).read_bytes(), files[str(landed.with_name(old))])

    def test_invalid_media_manifest_fails_before_target_connection(self):
        valid = {"category": "problem", "old_name": "p.jpg", "new_name": "p.png"}
        cases = [
            ("{", "Invalid --media-rename-map"),
            (json.dumps([None]), "entry 1: expected an object"),
            (json.dumps([dict(valid, category="avatar")]), "invalid category"),
            (json.dumps([dict(valid, old_name="")]), "old_name must be a single filename"),
            (json.dumps([dict(valid, new_name="../p.png")]), "new_name must be a safe Rhenium filename"),
            (json.dumps([valid, dict(valid, new_name="p.webp")]), "conflicting renames for problem/p.jpg"),
            (json.dumps([valid, dict(valid, old_name="other.jpg")]), "multiple source filenames map to problem/p.png"),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / "media_rename_map.json"
            args = ["migrate_mysql_to_pg.py", "--media-rename-map", str(manifest), "--truncate"]
            for body, expected in cases:
                with self.subTest(body=body):
                    manifest.write_text(body, encoding="utf-8")
                    with (
                        patch.object(sys, "argv", args),
                        patch.object(migration, "verify_target_schema") as verify,
                        patch.object(migration, "truncate_target_tables") as truncate,
                        self.assertRaisesRegex(SystemExit, expected),
                    ):
                        migration.main()
                    verify.assert_not_called()
                    truncate.assert_not_called()


class RepairLanguageTest(unittest.TestCase):
    def setUp(self):
        self.ids = {name: i for i, name in enumerate(sorted(migration.CANONICAL_LANGUAGES), 1)}
        self.report = repair.Report()

    def test_one_old_id_splits_into_two_fresh_import_ids(self):
        old = self.ids["C++ 17"]
        for sid, raw in enumerate(("C++", "C++ With O2"), 1):
            row = (sid, 1000, 42, "int main() {}", old, 4)
            source = [(sid, 1000, 42, row[3], raw)]
            change = repair.plan_submission(row, source, self.ids, self.report)
            expected = self.ids[migration.DEFAULT_LANG_NAME_ALIASES[migration.normalize_lang_key(raw)]]
            self.assertEqual(change.before, {"language_id": old})
            self.assertEqual(change.after, {"language_id": expected})
            repaired = (*row[:4], expected, 5)
            self.assertIsNone(repair.plan_submission(repaired, source, self.ids, self.report))

    def test_missing_ambiguous_and_unknown_submissions_are_isolated(self):
        row = (1, 1000, 42, "int main() {}", self.ids["C++ 17"], 4)
        source = (1, 1000, 42, row[3], "C++")
        for rows in ([], [source, source], [(1, 1000, 42, "modified code", "C++")],
                     [(1, 1000, 42, row[3], "Unknown")]):
            self.assertIsNone(repair.plan_submission(row, rows, self.ids, self.report))
        self.assertEqual(len(self.report.missing_source), 1)
        self.assertEqual(len(self.report.ambiguous), 3)

    def test_owner_repairs_only_the_previously_merged_group_and_checker(self):
        stamp = "2025-01-01T00:00:00+00:00"
        row = (1000, "P1000", "Test problem", "C++ 17", 3)
        source = [(1000, "P1000", "Original title", "C++WithO2")]
        existing = {self.ids["C++ 17"]: stamp, self.ids["Python 3"]: stamp}
        links = {"C++ 11": stamp, "C++ 11 With O2": stamp}
        change = repair.plan_owner("problem", row, source, existing, links, self.ids, self.report)
        self.assertEqual(change.after["spj_language"], "C++ 11 With O2")
        self.assertEqual(change.after["links"], {
            str(self.ids[name]): stamp for name in ("C++ 11", "C++ 11 With O2", "Python 3")
        })
        repaired = (*row[:3], change.after["spj_language"], 4)
        current = {int(key): value for key, value in change.after["links"].items()}
        self.assertIsNone(repair.plan_owner("problem", repaired, source, current, links,
                                            self.ids, self.report))

    def test_cpp20_spj_split_does_not_include_ordinary_submissions(self):
        row = (1002, "P1002", "SPJ-only O2", "C++ 20", 3)
        source = [(1002, "P1002", "SPJ-only O2", "c++20witho2")]
        change = repair.plan_owner("problem", row, source, {}, {}, self.ids, self.report)
        self.assertIsNotNone(change)
        self.assertEqual(change.after, {"links": {}, "spj_language": "C++ 20 With O2"})
        submission = (8, 1002, 42, "source", self.ids["C++ 20"], 4)
        self.assertIsNone(repair.plan_submission(
            submission, [(8, 1002, 42, "source", "C++ 20 With O2")], self.ids, self.report,
        ))


@unittest.skipUnless(os.getenv("LANGUAGE_HISTORY_TEST_PG_DSN"), "requires isolated MariaDB and PostgreSQL fixtures")
class LiveHistoryTest(unittest.TestCase):
    def test_split_matches_fresh_import_and_manifest_restores_history(self):
        history = os.environ["LANGUAGE_HISTORY_TEST_PG_DSN"]
        fresh = os.environ["LANGUAGE_HISTORY_FRESH_PG_DSN"]
        port = int(os.environ["LANGUAGE_HISTORY_TEST_MYSQL_PORT"])
        self.assertNotEqual(port, 3306)
        database = os.getenv("LANGUAGE_HISTORY_TEST_MYSQL_DB", "rhenium_language_0010_fixture")
        self.assertTrue(database.startswith("rhenium_language_0010_"))
        mysql = migration.MysqlConfig("127.0.0.1", port, "language_reader", "", database)
        root = migration.MysqlConfig(mysql.host, mysql.port, "root", "", mysql.database)
        with migration.open_mysql(root, streaming=False) as source:
            with source.cursor() as cur:
                for statement in SOURCE_SQL.split(";"):
                    if statement.strip():
                        cur.execute(statement)
        init = Path(__file__).resolve().parents[1] / "DB_init.sql"
        for dsn in (history, fresh):
            with migration.psycopg.connect(dsn) as pg:
                self.assertTrue(pg.info.dbname.startswith("rhenium_language_0010_"))
                pg.execute(init.read_text(encoding="utf-8"))
        with migration.psycopg.connect(history) as pg:
            pg.execute(HISTORY_SQL)

        with migration.psycopg.connect(fresh) as pg:
            pg.execute("UPDATE language SET is_enabled = FALSE WHERE name = 'C 11 With O2'")
        with self.assertRaisesRegex(RuntimeError, "Missing or disabled canonical languages: C 11 With O2"):
            migration.verify_target_schema(fresh)
        disabled = subprocess.run(self.command(fresh, mysql, "--dry-run"), text=True, capture_output=True)
        self.assertNotEqual(disabled.returncode, 0)
        self.assertIn("Missing or disabled canonical languages: C 11 With O2", disabled.stderr)
        with migration.psycopg.connect(fresh) as pg:
            pg.execute("UPDATE language SET is_enabled = TRUE WHERE name = 'C 11 With O2'")

        ids, names = migration.build_language_mappings(mysql, fresh)
        migration.migrate_problem(mysql, fresh, timezone.utc)
        migration.migrate_submission(mysql, fresh, timezone.utc, names)
        migration.migrate_problem_language(mysql, fresh, timezone.utc, ids)
        migration.migrate_contest_language(mysql, fresh, timezone.utc, ids)
        expected = self.languages(fresh)
        before = self.languages(history)
        before_rows = self.repair_rows(history)
        dry_run = self.run_repair(history, mysql, "--dry-run")
        self.assertEqual(dry_run["changes"], 7)
        self.assertEqual({(item["id"], item["reason"]) for item in dry_run["missing_source"]}, {
            (7, "legacy ID absent"), (1005, "legacy ID absent"), (1008, "legacy SPJ language absent"),
        })
        self.assertEqual({item["id"] for item in dry_run["ambiguous"]}, {6, 1001, 1006, 1007, 102})
        self.assertEqual({(item["table"], item["id"]) for item in dry_run["planned"]}, {
            ("submission", 1), ("submission", 2), ("submission", 3), ("problem", 1000), ("contest", 101),
            ("problem", 1002), ("problem", 1003),
        })
        spj_only = next(item for item in dry_run["planned"] if item["id"] == 1002)
        self.assertEqual(spj_only["before"], {"links": {}, "spj_language": "C++ 20"})
        self.assertEqual(spj_only["after"], {"links": {}, "spj_language": "C++ 20 With O2"})
        self.assertEqual(self.languages(history), before)
        self.assertEqual(self.repair_rows(history), before_rows)

        with tempfile.TemporaryDirectory() as directory:
            manifest = str(Path(directory) / "undo.json")
            self.assertEqual(self.run_repair(history, mysql, "--apply", "--manifest-out", manifest)["changes"], 7)
            actual = self.languages(history)
            self.assertEqual(actual[0][:5], expected[0][:5])
            self.assertEqual(actual[0][5:], before[0][5:])
            self.assertEqual(actual[1][:3], expected[1][:3])
            self.assertEqual(actual[1][-2], expected[1][-2])
            self.assertEqual(actual[1][-1], before[1][-1])
            self.assertEqual(actual[2][0], expected[2][0])
            target_ids = {1000, 1002, 1003}
            imported_spj = {row_id: checker for row_id, checker, _ in expected[3]}
            self.assertEqual([row for row in actual[3] if row[0] in target_ids], [
                (1000, "C++ 11 With O2", 2), (1002, "C++ 20 With O2", 2), (1003, "C++ 20 With O2", 2),
            ])
            for row_id, checker, _ in actual[3]:
                if row_id in target_ids | {1004}:
                    self.assertEqual(checker, imported_spj[row_id])
            expected_epochs = [("contest_detail", 101, 1)] + [
                ("problem_detail", row_id, 1) for row_id in sorted(target_ids)
            ]
            self.assertEqual(actual[4], expected_epochs)
            repaired_rows = self.repair_rows(history)
            self.assertEqual([row for row in repaired_rows[1] if row[0] not in target_ids],
                             [row for row in before_rows[1] if row[0] not in target_ids])
            self.assertEqual(self.run_repair(history, mysql, "--dry-run")["changes"], 0)
            empty = str(Path(directory) / "retry.json")
            self.assertEqual(self.run_repair(history, mysql, "--apply", "--manifest-out", empty)["changes"], 0)
            self.assertEqual(self.repair_rows(history), repaired_rows)
            self.assertEqual(self.languages(history), actual)

            self.assertEqual(self.run_repair(history, mysql, "--rollback", manifest)["rolled_back"], 7)
            reverted = self.languages(history)
            self.assertEqual(reverted[:3], before[:3])
            self.assertEqual(reverted[3], [
                (row_id, checker, version + 2 if row_id in target_ids else version)
                for row_id, checker, version in before[3]
            ])
            self.assertEqual(reverted[4], [(scope, row_id, ver + 1) for scope, row_id, ver in expected_epochs])
            reverted_rows = self.repair_rows(history)
            self.assertEqual(self.run_repair(history, mysql, "--rollback", manifest)["rolled_back"], 0)
            self.assertEqual(self.languages(history), reverted)
            self.assertEqual(self.repair_rows(history), reverted_rows)
            print("Live C++ 20 SPJ candidate and linked repair, import parity, no-write retries and rollback verified")

    @staticmethod
    def command(dsn, mysql, *mode):
        script = Path(__file__).with_name("repair_language_history.py")
        return [sys.executable, str(script), "--pg-dsn", dsn, "--mysql-port", str(mysql.port),
                "--mysql-user", mysql.user, "--mysql-db", mysql.database, "--source-tz", "+00:00", *mode]

    @staticmethod
    def run_repair(dsn, mysql, *mode):
        result = subprocess.run(LiveHistoryTest.command(dsn, mysql, *mode), text=True, capture_output=True)
        if result.returncode:
            raise AssertionError(result.stderr)
        return json.loads(result.stdout)

    @staticmethod
    def languages(dsn):
        with migration.psycopg.connect(dsn) as pg:
            return [pg.execute(query).fetchall() for query in (
                "SELECT s.id, l.name FROM submission s JOIN language l ON l.id = s.language_id ORDER BY s.id",
                "SELECT problem_id, name, pl.created_at FROM problem_language pl JOIN language l ON l.id = pl.language_id ORDER BY 1, 2",
                "SELECT contest_id, name, cl.created_at FROM contest_language cl JOIN language l ON l.id = cl.language_id ORDER BY 1, 2",
                "SELECT id, spj_language, judge_version FROM problem ORDER BY id",
                "SELECT scope, entity_id, version FROM cache_epoch WHERE scope IN ('problem_detail', 'contest_detail') ORDER BY 1, 2",
            )]

    @staticmethod
    def repair_rows(dsn):
        with migration.psycopg.connect(dsn) as pg:
            return [pg.execute(query).fetchall() for query in (
                "SELECT id, judge_version, updated_at, xmin::text, ctid::text FROM submission ORDER BY id",
                "SELECT id, spj_language, judge_version, updated_at, xmin::text, ctid::text FROM problem ORDER BY id",
                "SELECT scope, entity_id, version, updated_at, xmin::text, ctid::text FROM cache_epoch ORDER BY 1, 2",
                "SELECT problem_id, language_id, created_at, xmin::text, ctid::text FROM problem_language ORDER BY 1, 2",
                "SELECT contest_id, language_id, created_at, xmin::text, ctid::text FROM contest_language ORDER BY 1, 2",
            )]


if __name__ == "__main__":
    unittest.main()
