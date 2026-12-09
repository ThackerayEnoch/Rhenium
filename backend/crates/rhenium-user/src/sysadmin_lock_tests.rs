use super::*;
use sqlx::{PgPool, Postgres, Transaction};
use std::future::Future;
use std::task::Poll;

async fn fixture(pool: &PgPool) {
    // Minimal projections of the migration's three tables, isolated by sqlx::test.
    sqlx::raw_sql(
        "CREATE TABLE role(id bigint PRIMARY KEY, code text UNIQUE NOT NULL);
         CREATE TABLE user_account(id bigint PRIMARY KEY, is_disabled boolean NOT NULL DEFAULT FALSE, expire_at timestamptz);
         CREATE TABLE user_role(user_id bigint NOT NULL, role_id bigint NOT NULL, PRIMARY KEY(user_id,role_id));
         INSERT INTO role VALUES(1,'sysadmin');
         INSERT INTO user_account(id) VALUES(1),(10),(20);
         INSERT INTO user_role VALUES(10,1),(20,1);",
    ).execute(pool).await.unwrap();
}

async fn transaction(pool: &PgPool) -> Transaction<'static, Postgres> {
    let mut transaction = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL statement_timeout='5s'")
        .execute(&mut *transaction)
        .await
        .unwrap();
    let isolation: String = sqlx::query_scalar("SHOW transaction_isolation")
        .fetch_one(&mut *transaction)
        .await
        .unwrap();
    assert_eq!(isolation, "read committed");
    transaction
}

async fn lock_target(transaction: &mut Transaction<'_, Postgres>, id: i64) {
    let locked: i64 = sqlx::query_scalar("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_one(&mut **transaction)
        .await
        .unwrap();
    assert_eq!(locked, id);
}

async fn pid(transaction: &mut Transaction<'_, Postgres>) -> i32 {
    sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut **transaction)
        .await
        .unwrap()
}

// Poll the real contender until PostgreSQL itself reports the expected blocker.
// Time-based guesses cannot prove that a statement waited on the serialization row.
async fn assert_blocked<F: Future>(pool: &PgPool, holder: i32, contender: i32, future: F) {
    let mut future = std::pin::pin!(future);
    let observer = async {
        for _ in 0..1000 {
            let blocked: bool = sqlx::query_scalar("SELECT $1=ANY(pg_blocking_pids($2))")
                .bind(holder)
                .bind(contender)
                .fetch_one(pool)
                .await
                .unwrap();
            if blocked {
                return;
            }
        }
        panic!("PostgreSQL did not report the expected lock wait");
    };
    let mut observer = std::pin::pin!(observer);
    std::future::poll_fn(|context| {
        assert!(
            future.as_mut().poll(context).is_pending(),
            "contender bypassed the shared lock"
        );
        if observer.as_mut().poll(context).is_ready() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

async fn removal_race(pool: PgPool, first_disables: bool, second_disables: bool) {
    fixture(&pool).await;
    let mut first = transaction(&pool).await;
    let mut second = transaction(&pool).await;
    let holder = pid(&mut first).await;
    let contender = pid(&mut second).await;
    lock_sysadmin_role(&mut first).await.unwrap();
    lock_target(&mut first, 10).await;
    let first_id = UserId::new(10).unwrap();
    require_another_active_sysadmin(&active_sysadmins(&mut first).await.unwrap(), first_id)
        .unwrap();
    {
        let waiting = lock_sysadmin_role(&mut second);
        let mut waiting = std::pin::pin!(waiting);
        assert_blocked(&pool, holder, contender, waiting.as_mut()).await;
        if first_disables {
            sqlx::query("UPDATE user_account SET is_disabled=TRUE WHERE id=10")
                .execute(&mut *first)
                .await
                .unwrap();
        } else {
            sqlx::query("DELETE FROM user_role WHERE user_id=10")
                .execute(&mut *first)
                .await
                .unwrap();
        }
        first.commit().await.unwrap();
        waiting.await.unwrap();
    }
    lock_target(&mut second, 20).await;
    let active = active_sysadmins(&mut second).await.unwrap();
    assert_eq!(active, [UserId::new(20).unwrap()]);
    // Try the write in the same transaction to verify the rejection rolls it back.
    if second_disables {
        sqlx::query("UPDATE user_account SET is_disabled=TRUE WHERE id=20")
            .execute(&mut *second)
            .await
            .unwrap();
    } else {
        sqlx::query("DELETE FROM user_role WHERE user_id=20")
            .execute(&mut *second)
            .await
            .unwrap();
    }
    assert!(matches!(
        require_another_active_sysadmin(&active, UserId::new(20).unwrap()),
        Err(AppError::Business {
            code: ErrorCode::BadRequest,
            ..
        })
    ));
    second.rollback().await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_account ua JOIN user_role ur ON ur.user_id=ua.id WHERE ur.role_id=1 AND NOT ua.is_disabled").fetch_one(&pool).await.unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrations = false)]
#[ignore = "requires an explicitly configured disposable PostgreSQL DATABASE_URL"]
async fn concurrent_demotions_observe_committed_membership(pool: PgPool) {
    removal_race(pool, false, false).await;
}

#[sqlx::test(migrations = false)]
#[ignore = "requires an explicitly configured disposable PostgreSQL DATABASE_URL"]
async fn concurrent_disables_preserve_the_final_active_sysadmin(pool: PgPool) {
    removal_race(pool, true, true).await;
}

#[sqlx::test(migrations = false)]
#[ignore = "requires an explicitly configured disposable PostgreSQL DATABASE_URL"]
async fn demotion_then_disable_uses_the_same_serialization_lock(pool: PgPool) {
    removal_race(pool, false, true).await;
}

#[sqlx::test(migrations = false)]
#[ignore = "requires an explicitly configured disposable PostgreSQL DATABASE_URL"]
async fn disable_then_demotion_uses_the_same_serialization_lock(pool: PgPool) {
    removal_race(pool, true, false).await;
}

#[sqlx::test(migrations = false)]
#[ignore = "requires an explicitly configured disposable PostgreSQL DATABASE_URL"]
async fn ascending_ip_import_locks_and_lower_id_admin_target_do_not_form_a_cycle(pool: PgPool) {
    fixture(&pool).await;
    let mut import = transaction(&pool).await;
    let mut admin = transaction(&pool).await;
    let holder = pid(&mut import).await;
    let contender = pid(&mut admin).await;
    lock_target(&mut import, 1).await;
    lock_sysadmin_role(&mut admin).await.unwrap();
    {
        let waiting = lock_target(&mut admin, 1);
        let mut waiting = std::pin::pin!(waiting);
        assert_blocked(&pool, holder, contender, waiting.as_mut()).await;
        // The admin has acquired no other account, so the ascending import advances.
        lock_target(&mut import, 10).await;
        lock_target(&mut import, 20).await;
        import.commit().await.unwrap();
        waiting.await;
    }
    admin.rollback().await.unwrap();
}
