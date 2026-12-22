import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import nullcontext
from datetime import timezone
from pathlib import Path
from unittest.mock import MagicMock, patch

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
