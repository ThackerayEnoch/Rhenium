use super::TestResult;
use sqlx::PgPool;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) async fn init_database(url: &str) -> TestResult<(PgPool, String)> {
    let (server, db) = url.rsplit_once('/').ok_or("invalid fixture PG URL")?;
    if db != "rhenium_block1a" {
        return Err("use dedicated PostgreSQL database rhenium_block1a".into());
    }
    let base = PgPool::connect(url).await?;
    let name = format!(
        "rhenium_block1a_{}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    );
    let mut create = sqlx::QueryBuilder::new("CREATE DATABASE ");
    create.push(&name).build().execute(&base).await?;
    let url = format!("{server}/{name}");
    let database = PgPool::connect(&url).await?;
    for sql in [
        include_str!("../../../../../db/migrations/0001_init.sql"),
        include_str!("../../../../../db/migrations/0002_submission_judge_version.sql"),
        include_str!("../../../../../db/migrations/0003_submission_intermediate_idx.sql"),
        include_str!("../../../../../db/migrations/0004_problem_judge_case_mode.sql"),
        include_str!("../../../../../db/migrations/0005_problem_id_start_1000.sql"),
        include_str!("../../../../../db/migrations/0006_cache_version_epochs.sql"),
        include_str!("../../../../../db/migrations/0007_submission_user_problem_idx.sql"),
        include_str!("../../../../../db/migrations/0008_user_fixed_initial_password.sql"),
        include_str!("../../../../../db/migrations/0009_system_config_revisions.sql"),
        include_str!("../../../../../db/seed/001_init_rbac_languages.sql"),
    ] {
        sqlx::raw_sql(sql).execute(&database).await?;
    }
    let first_id = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros())?;
    sqlx::query("SELECT setval(pg_get_serial_sequence('submission','id'), $1, false)")
        .bind(first_id)
        .execute(&database)
        .await?;
    Ok((database, url))
}
