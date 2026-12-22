use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions},
    AssertSqlSafe, PgPool,
};
use std::{env, path::Path, time::Duration};
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const MIGRATIONS: [&str; 11] = [
    "0001_init.sql",
    "0002_submission_judge_version.sql",
    "0003_submission_intermediate_idx.sql",
    "0004_problem_judge_case_mode.sql",
    "0005_problem_id_start_1000.sql",
    "0006_cache_version_epochs.sql",
    "0007_submission_user_problem_idx.sql",
    "0008_user_fixed_initial_password.sql",
    "0009_system_config_revisions.sql",
    "0010_expand_language_catalog.sql",
    "0011_normalize_problem_visibility.sql",
];
const INIT_BUNDLE: &str = include_str!("../../../../db/DB_init.sql");
const RECORD_MIGRATION: &str = "INSERT INTO schema_migrations (version, filename) VALUES ($1, $2)";

#[derive(Clone, Copy)]
enum InstallPath {
    Bundle,
    Upgrade,
    Rollback,
}

#[tokio::test]
#[ignore = "requires E2E_PG_ADMIN_URL with database creation rights on a test PostgreSQL instance"]
async fn fresh_bundle_records_0011_and_replay_leaves_rows_untouched() -> TestResult {
    run_isolated(InstallPath::Bundle).await
}

#[tokio::test]
#[ignore = "requires E2E_PG_ADMIN_URL with database creation rights on a test PostgreSQL instance"]
async fn ordered_upgrade_normalizes_visibility_and_advances_only_affected_epochs() -> TestResult {
    run_isolated(InstallPath::Upgrade).await
}

#[tokio::test]
#[ignore = "requires E2E_PG_ADMIN_URL with database creation rights on a test PostgreSQL instance"]
async fn migration_and_bookkeeping_roll_back_together() -> TestResult {
    run_isolated(InstallPath::Rollback).await
}

async fn run_isolated(path: InstallPath) -> TestResult {
    let options: PgConnectOptions = env::var("E2E_PG_ADMIN_URL")?.parse()?;
    let pools = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5));
    let admin = pools.clone().connect_with(options.clone()).await?;
    let name = format!("rhenium_visibility_{}", Uuid::new_v4().simple());
    sqlx::raw_sql(AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&admin)
        .await?;
    let result = async {
        let db = pools.connect_with(options.database(&name)).await?;
        let test_db = db.clone();
        let test = tokio::spawn(async move {
            match path {
                InstallPath::Bundle => verify_bundle(&test_db).await,
                InstallPath::Upgrade => verify_upgrade(&test_db).await,
                InstallPath::Rollback => verify_rollback(&test_db).await,
            }
        });
        let result = test.await;
        db.close().await;
        result?
    }
    .await;
    let cleanup = sqlx::raw_sql(AssertSqlSafe(format!("DROP DATABASE {name}")))
        .execute(&admin)
        .await;
    result?;
    cleanup?;
    Ok(())
}

async fn migration_sql(filename: &str) -> TestResult<String> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../db/migrations");
    Ok(tokio::fs::read_to_string(directory.join(filename)).await?)
}

async fn apply_numbered(db: &PgPool, limit: usize) -> TestResult {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version BIGINT PRIMARY KEY, filename TEXT NOT NULL,
            applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(db)
    .await?;
    for (index, &filename) in MIGRATIONS[..limit].iter().enumerate() {
        let version = i64::try_from(index + 1)?;
        let applied: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = $1)")
                .bind(version)
                .fetch_one(db)
                .await?;
        if applied {
            continue;
        }
        let migration = migration_sql(filename).await?;
        let mut tx = db.begin().await?;
        sqlx::raw_sql(AssertSqlSafe(migration.as_str()))
            .execute(&mut *tx)
            .await?;
        sqlx::query(RECORD_MIGRATION)
            .bind(version)
            .bind(filename)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}

async fn verify_bundle(db: &PgPool) -> TestResult {
    sqlx::raw_sql(INIT_BUNDLE).execute(db).await?;
    sqlx::raw_sql(
        "INSERT INTO problem (id, title, visibility, updated_at) VALUES
         (1001, 'public', 1, '2000-01-01'),
         (1002, 'hidden', 2, '2000-01-01');
         INSERT INTO cache_epoch (scope, entity_id, version, updated_at)
         VALUES ('problem_display', 1001, 7, '2000-01-01');",
    )
    .execute(db)
    .await?;
    verify_install_and_replay(db).await
}

async fn seed_legacy(db: &PgPool) -> TestResult {
    sqlx::raw_sql(
        "INSERT INTO problem (id, title, visibility, updated_at) VALUES
         (1000, 'legacy zero', 0, '2000-01-01'),
         (1001, 'public', 1, '2000-01-01'),
         (1002, 'hidden', 2, '2000-01-01'),
         (1003, 'legacy three', 3, '2000-01-01');
         INSERT INTO cache_epoch (scope, entity_id, version, updated_at) VALUES
         ('problem_display', 1000, 7, '2000-01-01'),
         ('problem_display', 1001, 7, '2000-01-01'),
         ('problem_display', 1002, 7, '2000-01-01'),
         ('problem_detail', 1000, 7, '2000-01-01');",
    )
    .execute(db)
    .await?;
    Ok(())
}

async fn verify_upgrade(db: &PgPool) -> TestResult {
    apply_numbered(db, 10).await?;
    seed_legacy(db).await?;
    apply_numbered(db, MIGRATIONS.len()).await?;

    let actual: Vec<(i64, i16, bool)> =
        sqlx::query_as("SELECT id, visibility, updated_at > '2000-01-01' FROM problem ORDER BY id")
            .fetch_all(db)
            .await?;
    assert_eq!(
        actual,
        [
            (1000, 2, true),
            (1001, 1, false),
            (1002, 2, false),
            (1003, 2, true)
        ]
    );
    let epochs = epochs(db).await?;
    let versions: Vec<_> = epochs
        .iter()
        .filter(|(scope, _, _, _, _)| scope.starts_with("problem"))
        .map(|(scope, entity_id, version, _, _)| (scope.as_str(), *entity_id, *version))
        .collect();
    assert_eq!(
        versions,
        [
            ("problem_create", 0, 2),
            ("problem_detail", 1000, 7),
            ("problem_display", 1000, 8),
            ("problem_display", 1001, 7),
            ("problem_display", 1002, 7),
            ("problem_display", 1003, 1),
        ]
    );
    verify_install_and_replay(db).await
}

async fn verify_install_and_replay(db: &PgPool) -> TestResult {
    let before = snapshot(db).await?;
    let names: Vec<_> = before
        .visibility_checks
        .iter()
        .map(|row| row.0.as_str())
        .collect();
    assert_eq!(names, ["chk_problem_visibility"]);
    let versions: Vec<_> = before
        .ledger
        .iter()
        .map(|row| (row.0, row.1.as_str()))
        .collect();
    let expected: Vec<_> = (1_i64..=11).zip(MIGRATIONS).collect();
    assert_eq!(versions, expected);
    for invalid_sql in [
        "INSERT INTO problem (title, visibility) VALUES ('invalid', 0)",
        "UPDATE problem SET visibility = 0 WHERE id = 1001",
    ] {
        let result = sqlx::query(AssertSqlSafe(invalid_sql)).execute(db).await;
        assert!(matches!(result, Err(sqlx::Error::Database(error))
            if error.constraint() == Some("chk_problem_visibility") && error.is_check_violation()));
    }

    apply_numbered(db, MIGRATIONS.len()).await?;
    assert_eq!(snapshot(db).await?, before);
    let migration = migration_sql(MIGRATIONS[10]).await?;
    sqlx::raw_sql(AssertSqlSafe(migration.as_str()))
        .execute(db)
        .await?;
    assert_eq!(snapshot(db).await?, before);
    Ok(())
}

async fn verify_rollback(db: &PgPool) -> TestResult {
    apply_numbered(db, 10).await?;
    seed_legacy(db).await?;
    sqlx::query(
        "ALTER TABLE schema_migrations
         ADD CONSTRAINT fixture_reject_v11 CHECK (version <> 11)",
    )
    .execute(db)
    .await?;
    let before = snapshot(db).await?;
    let migration = migration_sql(MIGRATIONS[10]).await?;
    let mut tx = db.begin().await?;
    sqlx::raw_sql(AssertSqlSafe(migration.as_str()))
        .execute(&mut *tx)
        .await?;
    let normalized: i16 = sqlx::query_scalar("SELECT visibility FROM problem WHERE id = 1000")
        .fetch_one(&mut *tx)
        .await?;
    assert_eq!(normalized, 2);
    let failure = sqlx::query(RECORD_MIGRATION)
        .bind(11_i64)
        .bind(MIGRATIONS[10])
        .execute(&mut *tx)
        .await;
    assert!(matches!(failure, Err(sqlx::Error::Database(error))
        if error.constraint() == Some("fixture_reject_v11") && error.is_check_violation()));
    tx.rollback().await?;
    assert_eq!(snapshot(db).await?, before);
    Ok(())
}

type Epoch = (String, i64, i64, String, String);

#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    problems: Vec<(i64, i16, String, String)>,
    epochs: Vec<Epoch>,
    visibility_checks: Vec<(String, String)>,
    ledger: Vec<(i64, String, String, String)>,
}

async fn epochs(db: &PgPool) -> TestResult<Vec<Epoch>> {
    Ok(sqlx::query_as(
        "SELECT scope, entity_id, version, updated_at::text, xmin::text
         FROM cache_epoch ORDER BY scope, entity_id",
    )
    .fetch_all(db)
    .await?)
}

async fn snapshot(db: &PgPool) -> TestResult<Snapshot> {
    Ok(Snapshot {
        problems: sqlx::query_as(
            "SELECT id, visibility, updated_at::text, xmin::text FROM problem ORDER BY id",
        )
        .fetch_all(db)
        .await?,
        epochs: epochs(db).await?,
        visibility_checks: sqlx::query_as(
            "SELECT conname, oid::text FROM pg_constraint
             WHERE conrelid = 'public.problem'::regclass AND contype = 'c'
             AND conkey = ARRAY[(SELECT attnum FROM pg_attribute
                                  WHERE attrelid = conrelid AND attname = 'visibility')]
             ORDER BY conname",
        )
        .fetch_all(db)
        .await?,
        ledger: sqlx::query_as(
            "SELECT version, filename, applied_at::text, xmin::text
             FROM schema_migrations ORDER BY version",
        )
        .fetch_all(db)
        .await?,
    })
}
