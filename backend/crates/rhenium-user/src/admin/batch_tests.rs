use super::*;
use axum::{http::StatusCode, response::IntoResponse};
use rhenium_core::UserId;
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{
        atomic::AtomicUsize,
        mpsc::{channel, Receiver},
        Mutex,
    },
    time::{Duration, Instant},
};
use tokio::{sync::mpsc, time::timeout};

const TIMEOUT: Duration = Duration::from_secs(20);

fn context() -> RequestContext {
    RequestContext {
        trace_id: "fixture-import".into(),
        client_ip: None,
    }
}

async fn fixture_actor(pool: &PgPool) -> AuthSession {
    sqlx::raw_sql(include_str!(
        "../../../../../db/seed/001_init_rbac_languages.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
    let user_id: UserId = sqlx::query_scalar(
        "INSERT INTO user_account(username,nickname,password_hash,email,student_no)
         VALUES ('fixture_actor','actor','unused','stored@example.org','ST-1') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_role(user_id,role_id) SELECT $1,id FROM role WHERE code='teacher'",
    )
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
    AuthSession {
        user_id,
        username: "fixture_actor".into(),
        roles: vec![],
        perms: vec![perm::USER_CREATE.into()],
        login_ip: None,
        login_at: None,
    }
}

async fn effects(pool: &PgPool) -> (i64, i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_account),
                (SELECT count(*) FROM user_statistics),
                (SELECT count(*) FROM user_role),
                (SELECT count(*) FROM operation_log),
                (SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn pre_hash_conflicts_execute_zero_hash_calls_or_writes(pool: PgPool) {
    let actor = fixture_actor(&pool).await;
    let before = effects(&pool).await;
    let hash_calls = AtomicUsize::new(0);
    for row in [
        json!({"username":" FIXTURE_ACTOR ", "password":"Fixture123"}),
        json!({"username":"fixture_email", "password":"Fixture123", "email":" STORED@EXAMPLE.ORG "}),
        json!({"username":"fixture_student_no", "password":"Fixture123", "student_no":" ST-1 "}),
    ] {
        let request = serde_json::from_value(json!({"items":[row]})).unwrap();
        let error = import_users_with_hasher(
            pool.clone(),
            PasswordPolicyConfig::default(),
            actor.clone(),
            context(),
            request,
            import::FixedInitialPassword::default(),
            async |passwords: Vec<String>| {
                let mut hashes = Vec::new();
                for password in passwords {
                    hash_calls.fetch_add(1, Ordering::SeqCst);
                    hashes.push(rhenium_auth::hash_password(password).await?);
                }
                Ok(hashes)
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(
            error,
            AppError::Business {
                code: ErrorCode::UserAlreadyExists,
                ..
            }
        ));
        assert_eq!(error.into_response().status(), StatusCode::CONFLICT);
        assert_eq!(hash_calls.load(Ordering::SeqCst), 0);
        assert_eq!(effects(&pool).await, before);
    }
}

struct Workers {
    gates: Mutex<HashMap<String, Receiver<bool>>>,
    started: mpsc::UnboundedSender<String>,
    finished: mpsc::UnboundedSender<String>,
    active: AtomicUsize,
    peak: AtomicUsize,
}

impl Workers {
    fn release_gate(&self, password: &str) -> std::sync::mpsc::Sender<bool> {
        let (release, gate) = channel();
        self.gates.lock().unwrap().insert(password.to_owned(), gate);
        release
    }

    async fn hash(
        self: Arc<Self>,
        password: String,
        permit: OwnedSemaphorePermit,
        failed: Arc<AtomicBool>,
    ) -> AppResult<String> {
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak.fetch_max(active, Ordering::SeqCst);
            let gate = self.gates.lock().unwrap().remove(&password);
            let _ = self.started.send(password.clone());
            let failure = gate
                .expect("unexpected row scheduled")
                .recv_timeout(TIMEOUT)
                .unwrap();
            let result = if failure {
                Err(AppError::internal("injected hash failure"))
            } else {
                rhenium_auth::password::hash_password_sync_for_test(&password)
            };
            if result.is_err() {
                failed.store(true, Ordering::Release);
            }
            self.active.fetch_sub(1, Ordering::SeqCst);
            let _ = self.finished.send(password);
            result
        })
        .await
        .map_err(AppError::internal)?
    }
}

async fn next_event(events: &mut mpsc::UnboundedReceiver<String>) -> String {
    timeout(TIMEOUT, events.recv()).await.unwrap().unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn overlapping_batches_retain_permits_through_cancellation_and_error(pool: PgPool) {
    let actor = fixture_actor(&pool).await;
    let before = effects(&pool).await;
    // At least two slots are needed to exercise out-of-order completion even on single-core CI.
    let limit = batch_hash_parallelism().max(2);
    for cancel in [true, false] {
        let permits = Arc::new(Semaphore::new(limit));
        let (started, mut starts) = mpsc::unbounded_channel();
        let (finished, mut finishes) = mpsc::unbounded_channel();
        let workers = Arc::new(Workers {
            gates: Mutex::new(HashMap::new()),
            started,
            finished,
            active: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        });
        let passwords: Vec<_> = (0..limit + 2).map(|i| format!("FirstPass{i}")).collect();
        let releases: Vec<_> = passwords[..limit]
            .iter()
            .map(|p| workers.release_gate(p))
            .collect();
        let second_0 = workers.release_gate("SecondPass0");
        let second_1 = workers.release_gate("SecondPass1");
        let items: Vec<_> = passwords.iter().enumerate().map(|(index, password)| {
            json!({"username":format!("fixture_batch_{index}"), "password":password})
        }).collect();
        let task = {
            let (pool, actor, permits, workers) = (
                pool.clone(),
                actor.clone(),
                permits.clone(),
                workers.clone(),
            );
            tokio::spawn(async move {
                import_users_with_hasher(
                    pool,
                    PasswordPolicyConfig::default(),
                    actor,
                    context(),
                    serde_json::from_value(json!({"items":items})).unwrap(),
                    import::FixedInitialPassword::default(),
                    async |passwords| {
                        hash_batch_passwords(passwords, &permits, |password, permit, failed| {
                            workers.clone().hash(password, permit, failed)
                        })
                        .await
                    },
                )
                .await
            })
        };
        let mut first_starts = Vec::new();
        for _ in 0..limit {
            first_starts.push(next_event(&mut starts).await);
        }
        first_starts.sort_unstable();
        assert_eq!(first_starts, passwords[..limit]);

        let second = hash_batch_passwords(
            vec!["SecondPass0".into(), "SecondPass1".into()],
            &permits,
            |password, permit, failed| workers.clone().hash(password, permit, failed),
        );
        tokio::pin!(second);
        // Poll the second caller into the semaphore queue with every slot pinned.
        assert!(timeout(Duration::ZERO, &mut second).await.is_err());
        assert_eq!(permits.available_permits(), 0);
        assert!(starts.try_recv().is_err());
        if cancel {
            task.abort();
            assert!(task.await.unwrap_err().is_cancelled());
            assert_eq!(permits.available_permits(), 0);
        } else {
            releases[0].send(true).unwrap();
            assert_eq!(next_event(&mut finishes).await, "FirstPass0");
            let error = timeout(TIMEOUT, task).await.unwrap().unwrap().unwrap_err();
            assert_eq!(
                error.into_response().status(),
                StatusCode::INTERNAL_SERVER_ERROR
            );
            assert_eq!(workers.active.load(Ordering::SeqCst), limit - 1);
        }
        if cancel {
            releases[0].send(false).unwrap();
            assert_eq!(next_event(&mut finishes).await, "FirstPass0");
        }
        releases[1].send(false).unwrap();
        assert_eq!(next_event(&mut finishes).await, "FirstPass1");

        // Drive dispatch, then make row 1 finish while row 0 is still blocked.
        for _ in 0..2 {
            tokio::select! {
                row = next_event(&mut starts) => assert!(row.starts_with("SecondPass")),
                _ = &mut second => unreachable!("second batch completed before release"),
            }
        }
        second_1.send(false).unwrap();
        assert_eq!(next_event(&mut finishes).await, "SecondPass1");
        second_0.send(false).unwrap();
        assert_eq!(next_event(&mut finishes).await, "SecondPass0");
        let hashes = timeout(TIMEOUT, &mut second).await.unwrap().unwrap();
        assert_eq!(hashes.len(), 2);
        for (index, hash) in hashes.into_iter().enumerate() {
            assert_eq!(
                rhenium_auth::verify_password(format!("SecondPass{index}"), hash)
                    .await
                    .unwrap(),
                rhenium_auth::VerifyOutcome::Verified
            );
        }
        for release in &releases[2..] {
            release.send(false).unwrap();
        }
        let all = timeout(TIMEOUT, permits.acquire_many(limit as u32))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(workers.active.load(Ordering::SeqCst), 0);
        assert_eq!(workers.peak.load(Ordering::SeqCst), limit);
        assert!(starts.try_recv().is_err());
        drop(all);
        assert_eq!(permits.available_permits(), limit);
        assert_eq!(effects(&pool).await, before);
        eprintln!("overlapping batches: caller_cancelled={cancel}, peak_blocking_jobs={limit}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "hashing benchmark; set RHENIUM_ITEM71_BENCH_MODE and RHENIUM_ITEM71_BENCH_ROWS"]
async fn benchmark_batch_hashing() {
    let mode = std::env::var("RHENIUM_ITEM71_BENCH_MODE").unwrap();
    let count: usize = std::env::var("RHENIUM_ITEM71_BENCH_ROWS")
        .unwrap()
        .parse()
        .unwrap();
    let cutoff = batch_hash_parallelism();
    let passwords = vec!["FixtureBenchmark123".to_owned(); count];
    let started = Instant::now();
    let hashes = match mode.as_str() {
        "serial" => {
            let mut hashes = Vec::with_capacity(count);
            for password in passwords {
                hashes.push(rhenium_auth::hash_password(password).await.unwrap());
            }
            hashes
        }
        "parallel" => {
            let permits = BATCH_HASH_SEMAPHORE.get_or_init(|| Arc::new(Semaphore::new(cutoff)));
            hash_batch_passwords(passwords, permits, hash_password_with_failure_flag)
                .await
                .unwrap()
        }
        _ => unreachable!("benchmark mode"),
    };
    let elapsed = started.elapsed();
    let memory = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let rss = memory
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap_or("VmHWM unavailable");
    let salts: HashSet<_> = hashes
        .iter()
        .map(|hash| {
            assert!(hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
            hash.split('$').nth(4).unwrap()
        })
        .collect();
    assert_eq!(salts.len(), count);
    eprintln!(
        "{mode} {count} rows elapsed={elapsed:.3?}, available_cpus={:?}, N={cutoff}, {rss}",
        std::thread::available_parallelism()
    );
}
