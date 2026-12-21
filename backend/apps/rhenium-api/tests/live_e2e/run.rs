use super::*;

#[test]
#[ignore = "requires live PostgreSQL, Redis, and RabbitMQ"]
fn live_runtime_user_and_submission_journeys() -> TestResult {
    isolated(async |fixture| fixture.run().await)
}

#[test]
#[ignore = "requires live PostgreSQL, Redis, RabbitMQ, and an external browser driver"]
fn live_browser_submission_policy_bridge() -> TestResult {
    isolated(async |fixture| {
        let info = std::env::var("E2E_BROWSER_INFO")?;
        let done = std::env::var("E2E_BROWSER_DONE")?;
        fixture.start_api(false)?;
        fixture.wait_until_healthy().await?;
        let admin = authenticated_client(
            login(
                &fixture.client,
                &fixture.base_url,
                ADMIN_USERNAME,
                ADMIN_PASSWORD,
            )
            .await?,
        )
        .await?;
        envelope(
            admin
                .post(format!("{}/api/admin/users", fixture.base_url))
                .json(&json!({
                    "username": "e2e_browser_user",
                    "password": "E2e-browser-Password-42!",
                    "need_change_password": false,
                })),
            StatusCode::CREATED,
        )
        .await?;
        tokio::fs::write(&info, &fixture.base_url).await?;
        tokio::time::timeout(Duration::from_secs(120), async {
            loop {
                if tokio::fs::read_to_string(&done)
                    .await
                    .is_ok_and(|value| !value.trim().is_empty())
                {
                    return Ok::<(), Box<dyn std::error::Error>>(());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await??;
        Ok(())
    })
}

#[test]
#[ignore = "requires live PostgreSQL, Redis, and RabbitMQ"]
fn live_system_configuration() -> TestResult {
    isolated(async |fixture| {
        fixture.start_api(false)?;
        fixture.wait_until_healthy().await?;
        let admin = authenticated_client(
            login(
                &fixture.client,
                &fixture.base_url,
                ADMIN_USERNAME,
                ADMIN_PASSWORD,
            )
            .await?,
        )
        .await?;
        system_config::run(fixture, &admin).await
    })
}

fn isolated(journey: impl AsyncFnOnce(&mut Fixture) -> TestResult) -> TestResult {
    // Own the fixture before the first mutation. Both errors and assertion panics
    // pass through awaited teardown while the runtime is still alive.
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let mut fixture = Fixture::new()?;
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(90), fixture.prepare()).await??;
            journey(&mut fixture).await
        })
    }));
    let cleanup = runtime.block_on(fixture.cleanup());
    runtime.shutdown_timeout(Duration::from_secs(2));
    match outcome {
        Ok(result) => {
            result?;
            cleanup
        }
        Err(panic) => {
            if let Err(error) = cleanup {
                eprintln!("isolated fixture cleanup failed: {error}");
            }
            std::panic::resume_unwind(panic)
        }
    }
}

#[path = "feature_policy.rs"]
pub(super) mod feature_policy;

#[test]
#[ignore = "requires live PostgreSQL, Redis, and RabbitMQ"]
fn live_account_feature_policy() -> TestResult {
    isolated(async |fixture| {
        fixture.start_api(false)?;
        fixture.wait_until_healthy().await?;
        let admin = authenticated_client(
            login(
                &fixture.client,
                &fixture.base_url,
                ADMIN_USERNAME,
                ADMIN_PASSWORD,
            )
            .await?,
        )
        .await?;
        feature_policy::run(fixture, &admin).await
    })
}
