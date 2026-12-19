use rhenium_infra::db::{
    bump_cache_epoch, bump_cache_epochs_batch, confirm_session_revocations_batch,
    due_session_revocations, enqueue_session_revocations, load_cache_epochs,
    retry_session_revocations_batch,
};
use sqlx::PgPool;

const MIGRATION: &str = include_str!("../../../../db/migrations/0006_cache_version_epochs.sql");

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL instance via RHENIUM_EPOCH_TEST_PG_URL"]
async fn cache_epochs_and_session_outbox_follow_the_owning_transaction(
) -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(&std::env::var("RHENIUM_EPOCH_TEST_PG_URL")?).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA rhenium_epoch_migration_test;
         SET LOCAL search_path TO rhenium_epoch_migration_test;",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::raw_sql(MIGRATION).execute(&mut *tx).await?;
    let index_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_indexes WHERE schemaname='rhenium_epoch_migration_test'
         AND (indexname='idx_session_revocation_outbox_due'
              OR (indexname='idx_session_revocation_outbox_user_epoch'
                  AND indexdef LIKE '%(user_id, min_session_epoch)'))",
    )
    .fetch_one(&mut *tx)
    .await?;
    assert_eq!(index_count, 2);
    let epoch_primary_key: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM pg_constraint c
            JOIN pg_class t ON t.oid=c.conrelid
            JOIN pg_namespace n ON n.oid=t.relnamespace
            WHERE n.nspname='rhenium_epoch_migration_test'
              AND t.relname='cache_epoch' AND c.contype='p'
              AND (SELECT array_agg(a.attname ORDER BY key_column.ordinality)
                   FROM unnest(c.conkey) WITH ORDINALITY AS key_column(attnum, ordinality)
                   JOIN pg_attribute a ON a.attrelid=t.oid AND a.attnum=key_column.attnum)
                  = ARRAY['scope','entity_id']::name[]
        )",
    )
    .fetch_one(&mut *tx)
    .await?;
    assert!(epoch_primary_key);
    let singletons = [
        ("rbac_global", 0),
        ("sysadmin_members", 0),
        ("config_public", 0),
        ("notices_global", 0),
        ("tags_global", 0),
        ("languages_global", 0),
        ("problem_create", 0),
        ("contest_create", 0),
        ("user_create", 0),
        ("issue_create", 0),
    ];
    assert_eq!(load_cache_epochs(&mut *tx, &singletons).await?, [1; 10]);
    assert_eq!(bump_cache_epoch(&mut tx, "config_public", 0).await?, 2);
    sqlx::raw_sql(MIGRATION).execute(&mut *tx).await?;
    assert_eq!(
        load_cache_epochs(&mut *tx, &[("config_public", 0)]).await?,
        [2]
    );

    let requested = [
        ("user_session", 47),
        ("config_public", 0),
        ("user_session", 42),
    ];
    assert_eq!(load_cache_epochs(&mut *tx, &requested).await?, [0, 2, 0]);
    sqlx::query("SAVEPOINT business_write")
        .execute(&mut *tx)
        .await?;
    let bumped = bump_cache_epochs_batch(&mut tx, "user_session", &[47, 42, 47]).await?;
    assert_eq!(bumped, [(42, 1), (47, 1)]);
    let rows = enqueue_session_revocations(&mut tx, &bumped).await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(load_cache_epochs(&mut *tx, &requested).await?, [1, 2, 1]);
    assert_eq!(
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT user_id, min_session_epoch FROM session_revocation_outbox ORDER BY user_id"
        )
        .fetch_all(&mut *tx)
        .await?,
        bumped
    );
    sqlx::query("ROLLBACK TO SAVEPOINT business_write")
        .execute(&mut *tx)
        .await?;
    assert_eq!(load_cache_epochs(&mut *tx, &requested).await?, [0, 2, 0]);
    let pending = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM session_revocation_outbox")
        .fetch_one(&mut *tx)
        .await?;
    assert_eq!(pending, 0);
    tx.rollback().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL instance via RHENIUM_EPOCH_TEST_PG_URL"]
async fn cache_loader_snapshot_keeps_counts_and_rows_at_the_same_version(
) -> Result<(), Box<dyn std::error::Error>> {
    use rhenium_infra::db::begin_read_snapshot;
    use std::time::Duration;

    tokio::time::timeout(Duration::from_secs(15), async {
        let pool = PgPool::connect(&std::env::var("RHENIUM_EPOCH_TEST_PG_URL")?).await?;
        let mut guard = pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(762451903704521)")
            .execute(&mut *guard)
            .await?;
        sqlx::query("CREATE TABLE rhenium_snapshot_test (id bigint)")
            .execute(&pool)
            .await?;
        let outcome = async {
            let mut read = begin_read_snapshot(&pool).await?;
            let read_only: String = sqlx::query_scalar("SHOW transaction_read_only")
                .fetch_one(&mut *read)
                .await?;
            let isolation: String = sqlx::query_scalar("SHOW transaction_isolation")
                .fetch_one(&mut *read)
                .await?;
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM rhenium_snapshot_test")
                .fetch_one(&mut *read)
                .await?;
            sqlx::query("INSERT INTO rhenium_snapshot_test VALUES (1)")
                .execute(&pool)
                .await?;
            let rows: Vec<i64> = sqlx::query_scalar("SELECT id FROM rhenium_snapshot_test")
                .fetch_all(&mut *read)
                .await?;
            read.commit().await?;
            Ok::<_, Box<dyn std::error::Error>>((read_only, isolation, count, rows))
        }
        .await;
        sqlx::query("DROP TABLE rhenium_snapshot_test")
            .execute(&pool)
            .await?;
        guard.rollback().await?;
        let (read_only, isolation, count, rows) = outcome?;
        assert_eq!(read_only, "on");
        assert_eq!(isolation, "repeatable read");
        assert_eq!(count, 0);
        assert!(
            rows.is_empty(),
            "a concurrent insert cannot appear in the same snapshot"
        );
        Ok(())
    })
    .await?
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL instance via RHENIUM_EPOCH_TEST_PG_URL"]
async fn batch_confirmation_preserves_unconfirmed_and_newer_generations(
) -> Result<(), Box<dyn std::error::Error>> {
    use sqlx::postgres::PgPoolOptions;

    let url = std::env::var("RHENIUM_EPOCH_TEST_PG_URL")?;
    let admin = PgPool::connect(&url).await?;
    let mut guard = admin.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(762451903704522)")
        .execute(&mut *guard)
        .await?;
    sqlx::query("CREATE SCHEMA rhenium_confirm_test")
        .execute(&admin)
        .await?;
    let outcome = async {
        let pool = PgPoolOptions::new()
            .after_connect(|conn, _| {
                Box::pin(async {
                    sqlx::query("SET search_path TO rhenium_confirm_test")
                        .execute(conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await?;
        sqlx::raw_sql(MIGRATION).execute(&pool).await?;
        let mut tx = pool.begin().await?;
        enqueue_session_revocations(&mut tx, &[(11, 1), (11, 2), (11, 3), (12, 1), (13, 1)])
            .await?;
        tx.commit().await?;
        confirm_session_revocations_batch(&pool, &[(11, 2), (13, 1)]).await?;
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT user_id, min_session_epoch FROM session_revocation_outbox ORDER BY user_id",
        )
        .fetch_all(&pool)
        .await?;
        pool.close().await;
        Ok::<_, Box<dyn std::error::Error>>(rows)
    }
    .await;
    sqlx::query("DROP SCHEMA rhenium_confirm_test CASCADE")
        .execute(&admin)
        .await?;
    guard.rollback().await?;
    assert_eq!(outcome?, [(11, 3), (12, 1)]);
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL instance via RHENIUM_EPOCH_TEST_PG_URL"]
async fn outbox_batch_retry_updates_once_and_confirms_only_completed_generations(
) -> Result<(), Box<dyn std::error::Error>> {
    use sqlx::postgres::PgPoolOptions;

    let url = std::env::var("RHENIUM_EPOCH_TEST_PG_URL")?;
    let admin = PgPool::connect(&url).await?;
    let mut guard = admin.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(762451903704523)")
        .execute(&mut *guard)
        .await?;
    sqlx::query("CREATE SCHEMA rhenium_retry_test")
        .execute(&admin)
        .await?;
    let outcome = async {
        let pool = PgPoolOptions::new()
            .after_connect(|conn, _| {
                Box::pin(async {
                    sqlx::query("SET search_path TO rhenium_retry_test")
                        .execute(conn)
                        .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await?;
        let outcome = check_outbox_batches(&pool).await;
        pool.close().await;
        outcome
    }
    .await;
    sqlx::query("DROP SCHEMA rhenium_retry_test CASCADE")
        .execute(&admin)
        .await?;
    guard.rollback().await?;
    outcome
}

async fn check_outbox_batches(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    sqlx::raw_sql(MIGRATION).execute(pool).await?;
    sqlx::raw_sql(
        "CREATE TABLE outbox_updates (marker int);
         CREATE FUNCTION count_outbox_update() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             INSERT INTO outbox_updates VALUES (1);
             RETURN NULL;
         END;
         $$;
         CREATE TRIGGER count_outbox_update AFTER UPDATE ON session_revocation_outbox
         FOR EACH STATEMENT EXECUTE FUNCTION count_outbox_update();",
    )
    .execute(pool)
    .await?;
    for size in [1_i64, 100] {
        sqlx::query("TRUNCATE session_revocation_outbox, outbox_updates")
            .execute(pool)
            .await?;
        let mut tx = pool.begin().await?;
        let user_epochs: Vec<_> = (101..101 + size).map(|user| (user, 7)).collect();
        let failed = enqueue_session_revocations(&mut tx, &user_epochs).await?;
        enqueue_session_revocations(&mut tx, &[(11, 1), (11, 2), (11, 3)]).await?;
        tx.commit().await?;
        let retries: Vec<_> = failed.iter().map(|row| (row.id, row.user_id)).collect();
        retry_session_revocations_batch(pool, &[]).await?;
        retry_session_revocations_batch(pool, &retries).await?;
        let update_calls: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox_updates")
            .fetch_one(pool)
            .await?;
        assert_eq!(update_calls, 1, "{size} retries must issue a single UPDATE");
        confirm_session_revocations_batch(pool, &[(11, 2)]).await?;
        assert_eq!(
            due_session_revocations(pool, 101)
                .await?
                .into_iter()
                .map(|(row, attempts)| (row.user_id, row.min_session_epoch, attempts))
                .collect::<Vec<_>>(),
            [(11, 3, 0)],
            "confirmed generations must never be returned as due again"
        );
        confirm_session_revocations_batch(pool, &[(11, 2)]).await?;
        let rows: Vec<(i64, i64, i64, i32, bool)> = sqlx::query_as(
            "SELECT id, user_id, min_session_epoch, attempts,
                    next_retry_at BETWEEN created_at + user_id * INTERVAL '1 second'
                                      AND NOW() + user_id * INTERVAL '1 second'
             FROM session_revocation_outbox ORDER BY user_id",
        )
        .fetch_all(pool)
        .await?;
        assert_eq!(rows.len(), failed.len() + 1);
        assert_eq!(rows[0].1, 11);
        assert_eq!(rows[0].2, 3);
        assert_eq!(rows[0].3, 0);
        let mut expected: Vec<_> = failed
            .iter()
            .map(|row| (row.id, row.user_id, row.min_session_epoch, 1, true))
            .collect();
        expected.sort_unstable_by_key(|row| row.1);
        assert_eq!(rows[1..], expected);
    }
    Ok(())
}
