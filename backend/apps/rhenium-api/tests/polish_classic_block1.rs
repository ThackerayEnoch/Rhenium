#[path = "polish_classic_block1/admin_problem_catalog.rs"]
mod admin_problem_catalog;
#[path = "polish_classic_block1/contest_statistics.rs"]
mod contest_statistics;
#[path = "polish_classic_block1/fixture.rs"]
mod fixture;
#[path = "polish_classic_block1/projections.rs"]
mod projections;
#[path = "polish_classic_block1/rank.rs"]
mod rank;
#[path = "polish_classic_block1/student_statistics.rs"]
mod student_statistics;
#[path = "polish_classic_block1/window.rs"]
mod window;

use fixture::{Fixture, TestResult};
use std::time::Duration;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires empty one-time POLISH_CLASSIC_{PG,REDIS,AMQP}_URL services on loopback"]
async fn classic_api_projections_and_dual_process_scoreboard() -> TestResult {
    tokio::time::timeout(Duration::from_secs(90), async {
        let fixture = Fixture::new().await?;
        let a = fixture.start_node("a", true).await?;
        let b = fixture.start_node("b", true).await?;
        let client = fixture.login(&a).await?;
        let data = projections::seed(&fixture).await?;
        projections::check(&fixture, &client, &a, &data).await?;
        rank::check(&fixture, &client, [&a, &b], &data).await?;
        window::check(&fixture).await?;
        admin_problem_catalog::check(&fixture, &client, &a).await?;
        let statistics = contest_statistics::check(&fixture, &client, &a).await?;
        student_statistics::check(&fixture, &client, &a, statistics).await?;
        a.stop().await?;
        b.stop().await
    })
    .await?
}
