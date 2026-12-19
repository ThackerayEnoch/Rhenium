use super::*;
use crate::catalog::Catalog;
use rhenium_infra::cache::RedisKey;

pub(super) async fn run(fixture: &mut Fixture) -> TestResult {
    let a = fixture
        .start_node("cached", true, "http://127.0.0.1:0")
        .await?;
    let b = fixture
        .start_node("bypass", false, "http://127.0.0.1:0")
        .await?;
    let admin = admin(fixture, &a).await?;
    let data = Catalog::create(fixture, &a, &admin, &[]).await?;
    let case = super::judge::add_case(&admin, &a, data.problem, 0).await?;
    super::judge::submit_and_receive(fixture, &admin, &a, &data, None).await?;
    data.announce(&admin, &a).await?;
    let mut cached = Vec::new();
    for (path, _) in data.paths() {
        cached.push(get(&admin, &a.base, &path).await?);
    }
    let current = get(&admin, &a.base, super::monitor::PATH).await?;
    let db = fixture.db().await?;

    // Seed alternate fixture data while preserving the generation to distinguish a
    // PostgreSQL bypass from a read of a preexisting, valid-generation cache entry.
    sqlx::query("UPDATE tag SET name='Direct tag' WHERE id=$1")
        .bind(data.tag)
        .execute(&db)
        .await?;
    sqlx::query("UPDATE problem SET title='Direct problem', time_limit_ms=1700 WHERE id=$1")
        .bind(data.problem)
        .execute(&db)
        .await?;
    sqlx::query("UPDATE contest SET title='Direct contest' WHERE id=$1")
        .bind(data.contest)
        .execute(&db)
        .await?;
    sqlx::query("UPDATE contest_problem SET time_limit_ms=2600 WHERE contest_id=$1")
        .bind(data.contest)
        .execute(&db)
        .await?;
    sqlx::query("UPDATE contest_notification SET title='Direct announcement' WHERE contest_id=$1")
        .bind(data.contest)
        .execute(&db)
        .await?;
    sqlx::query("UPDATE problem_case SET input_file='direct.in' WHERE id=$1")
        .bind(case)
        .execute(&db)
        .await?;

    let tag_paths = data.paths();
    let checks = [
        ("/data/0/name", json!("Direct tag")),
        ("/data/title", json!("Direct problem")),
        ("/data/title", json!("Direct contest")),
        ("/data/0/title", json!("Direct announcement")),
        ("/data/0/time_limit_ms", json!(2600)),
        ("/data/time_limit_ms", json!(2600)),
    ];
    let mut redis = fixture.redis().await?;
    let pid = rhenium_core::ProblemId::try_from(data.problem)?;
    let cid = rhenium_core::ContestId::try_from(data.contest)?;
    for legacy in [
        RedisKey::ContestInfo(cid),
        RedisKey::ContestProblemLimits { cid, pid },
        RedisKey::ProblemJudgeInfo { pid, version: 2 },
        RedisKey::ProblemTestcaseInfo { pid, version: 2 },
    ] {
        redis::cmd("SET")
            .arg(legacy.as_key())
            .arg("stale legacy fixture")
            .query_async::<()>(&mut redis)
            .await?;
    }
    for (((path, prefix), old), (pointer, expected)) in
        tag_paths.into_iter().zip(cached).zip(checks)
    {
        assert_ne!(old.pointer(pointer), Some(&expected));
        assert_eq!(
            get(&admin, &b.base, &path).await?.pointer(pointer),
            Some(&expected)
        );
        assert_loaders(&[&b], &prefix, 1).await?;
    }
    let before = get(&admin, &b.base, super::monitor::PATH).await?;
    let count = before["data"]["summary"]["total_submissions"]
        .as_i64()
        .ok_or("missing total_submissions on the bypass node")?;
    assert_eq!(current["data"]["summary"]["total_submissions"], count);
    let task = super::judge::submit_and_receive(fixture, &admin, &b, &data, None).await?;
    let updated = get(&admin, &b.base, super::monitor::PATH).await?;
    assert_eq!(updated["data"]["summary"]["total_submissions"], count + 1);
    assert_eq!(task.time_limit_ms, 1700);
    assert_eq!(task.cases[0].input_file, "direct.in");
    assert_loaders(&[&b], "prob_judge:", 0).await?;
    assert_loaders(&[&b], "prob_tc:", 0).await?;
    assert_loaders(&[&a], "mon_ov:", 1).await?;
    assert_loaders(&[&b], "mon_ov:", 0).await?;
    Ok(())
}
