import os
from pathlib import Path
import socket
import subprocess
import sys
import unittest
import uuid

import psycopg
from psycopg import sql
from psycopg.conninfo import make_conninfo


DB = Path(__file__).resolve().parents[1]
IMPORTER = DB / "legacy-migration/migrate_mysql_to_pg.py"


@unittest.skipUnless(os.getenv("B4_CONFIG_TEST_PSQL_URL"), "requires a disposable PostgreSQL server")
class LegacyBindingPreflightTest(unittest.TestCase):
    def setUp(self):
        self.admin = psycopg.connect(os.environ["B4_CONFIG_TEST_PSQL_URL"], autocommit=True)
        self.addCleanup(self.admin.close)
        name = "legacy_binding_" + uuid.uuid4().hex
        identifier = sql.Identifier(name)
        self.admin.execute(sql.SQL("CREATE DATABASE {}").format(identifier))
        self.addCleanup(self.admin.execute, sql.SQL("DROP DATABASE {}").format(identifier))
        self.dsn = make_conninfo(os.environ["B4_CONFIG_TEST_PSQL_URL"], dbname=name)
        self.pg = psycopg.connect(self.dsn, autocommit=True)
        self.addCleanup(self.pg.close)
        for migration in sorted((DB / "migrations").glob("*.sql")):
            if not migration.name.startswith("0013_"):
                self.pg.execute(migration.read_text())
        self.pg.execute((DB / "seed/001_init_rbac_languages.sql").read_text())
        self.pg.execute("""
            INSERT INTO user_account (id, username, nickname, password_hash)
            VALUES (4242, 'preflight_fixture', 'Preflight fixture', 'unused');
            INSERT INTO user_statistics (user_id) VALUES (4242);
            INSERT INTO user_role (user_id, role_id) SELECT 4242, id FROM role WHERE code = 'user';
            INSERT INTO cache_epoch (scope, entity_id, version) VALUES ('user_profile', 4242, 2);
        """)

    def upgrade(self):
        self.pg.execute(next((DB / "migrations").glob("0013_*.sql")).read_text())

    def truncate_via_cli(self):
        # A bound non-listening socket makes the importer stop at the first MySQL access.
        with socket.socket() as unavailable:
            unavailable.bind(("127.0.0.1", 0))
            return subprocess.run(
                [
                    sys.executable, str(IMPORTER), "--pg-dsn", self.dsn, "--truncate",
                    "--mysql-host", "127.0.0.1", "--mysql-port", str(unavailable.getsockname()[1]),
                ],
                capture_output=True, text=True, timeout=20, check=False,
            )

    def snapshot(self):
        return subprocess.check_output(
            ["pg_dump", "--data-only", "--restrict-key=B1Fixture", "--dbname", self.dsn],
            text=True,
        )

    def test_nonempty_bindings_abort_real_cli_without_data_change(self):
        self.upgrade()
        self.pg.execute("""
            INSERT INTO legacy_hustoj_user_binding (legacy_user_id, user_id, bound_source)
            VALUES ('legacy_fixture', 4242, 'test');
        """)
        before = self.snapshot()
        result = self.truncate_via_cli()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("Import aborted: legacy_hustoj_user_binding contains existing bindings", result.stderr)
        self.assertNotIn("usage:", result.stderr)
        self.assertEqual(self.snapshot(), before)

    def assert_truncate_allowed(self):
        result = self.truncate_via_cli()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("Truncating", result.stderr)
        self.assertIn("Can't connect to MySQL server", result.stderr)
        self.assertEqual(self.pg.execute("SELECT count(*) FROM user_account").fetchone(), (0,))
        self.assertEqual(self.pg.execute("SELECT count(*) FROM cache_epoch WHERE entity_id <> 0").fetchone(), (0,))

    def test_pre_0013_schema_allows_real_cli_truncate(self):
        self.assert_truncate_allowed()

    def test_empty_bindings_allow_real_cli_truncate(self):
        self.upgrade()
        self.assert_truncate_allowed()
