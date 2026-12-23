use super::*;
use rhenium_core::{
    InternalJudgeCaseResult, InternalJudgeResult, InternalJudgeTask, JudgeResultState, JudgeStatus,
};
use rhenium_infra::mq::{topology, MqConfig, MqConsumer};

pub(super) async fn run(
    f: &mut Fixture,
    admin: &Client,
    student: &Client,
    problem_id: i64,
    practice_language: i64,
    contest_language: i64,
    contest_id: i64,
) -> TestResult {
    let mq = MqClient::connect(&MqConfig {
        amqp_url: f.rabbit_base_url.clone(),
        consumer_prefetch: 8,
    })
    .await?;
    f.mq = Some(mq.clone());
    let mut task_consumer = mq
        .consume(topology::JUDGE_TASK_QUEUE, "e2e-task-probe")
        .await?;

    let practice_submit_id = submit(f, student, problem_id, practice_language, None).await?;
    let (practice_task, delivery_tag) = next_task(&mut task_consumer).await?;
    assert_eq!(practice_task.submit_id.get(), practice_submit_id);
    assert_eq!(practice_task.problem_id.get(), problem_id);
    assert!(practice_task.contest_id.is_none());
    assert_eq!(practice_task.language_id, practice_language);
    assert_eq!(practice_task.submission_judge_version, 1);
    assert!(!practice_task.cases.is_empty());
    let pending = get(
        student,
        f,
        &format!("/api/submissions/{practice_submit_id}/status"),
    )
    .await?;
    assert_pending_counts(&pending["data"], practice_task.cases.len());
    task_consumer.ack(delivery_tag).await?;
    mq.publish_json(
        topology::JUDGE_RESULT_QUEUE,
        &finished_result(&practice_task, JudgeStatus::Accepted)?,
    )
    .await?;
    wait_for_accepted(f, student, practice_submit_id).await?;
    let submission_detail = get(
        student,
        f,
        &format!("/api/submissions/{practice_submit_id}"),
    )
    .await?;
    assert_eq!(
        submission_detail["data"]["problem_title"],
        "Public E2E Problem"
    );
    assert_eq!(submission_detail["data"]["username"], STUDENT_USERNAME);
    let submission_list = get(student, f, "/api/submissions?mine=true").await?;
    let submission = submission_list["data"]["items"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|item| item["submit_id"] == practice_submit_id)
        })
        .ok_or("submission list omitted the practice submission")?;
    assert_eq!(submission["problem_title"], "Public E2E Problem");
    assert_eq!(submission["username"], STUDENT_USERNAME);
    let profile = get(student, f, "/api/users/me").await?;
    assert!(
        profile["data"]["stats"]["solved_count"]
            .as_i64()
            .ok_or("profile omitted integer data.stats.solved_count")?
            >= 1
    );
    let problem = get(student, f, &format!("/api/problems/{problem_id}")).await?;
    assert!(
        problem["data"]["submission_count"]
            .as_i64()
            .ok_or("problem omitted integer data.submission_count")?
            >= 1
    );
    assert!(
        problem["data"]["ac_count"]
            .as_i64()
            .ok_or("problem omitted integer data.ac_count")?
            >= 1
    );
    assert_eq!(problem["data"]["is_solved"], true);

    let contest_submit_id =
        submit(f, student, problem_id, contest_language, Some(contest_id)).await?;
    let (contest_task, delivery_tag) = next_task(&mut task_consumer).await?;
    assert_eq!(contest_task.submit_id.get(), contest_submit_id);
    assert_eq!(contest_task.problem_id.get(), problem_id);
    assert_eq!(contest_task.contest_id.map(|id| id.get()), Some(contest_id));
    assert_eq!(contest_task.language_id, contest_language);
    assert_eq!(contest_task.submission_judge_version, 1);
    assert_eq!(contest_task.time_limit_ms, 1500);
    assert!(!contest_task.cases.is_empty());
    task_consumer.ack(delivery_tag).await?;
    mq.publish_json(
        topology::JUDGE_RESULT_QUEUE,
        &finished_result(&contest_task, JudgeStatus::Accepted)?,
    )
    .await?;
    wait_for_accepted(f, student, contest_submit_id).await?;
    let contest_list = get(student, f, "/api/contests").await?;
    let contest = contest_list["data"]["items"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["id"] == contest_id))
        .ok_or("contest hall omitted the running contest")?;
    assert_eq!(contest["creator_username"], "e2e_sysadmin");
    assert!(contest["creator_nickname"].as_str().is_some());
    assert_eq!(contest["problem_count"], 1);
    assert_eq!(contest["solved_count"], 1);
    let overview = get(student, f, &format!("/api/contests/{contest_id}")).await?;
    assert_eq!(overview["data"]["solved_count"], 1);
    let rank_path = format!("/api/contests/{contest_id}/rank");
    let cached_rank = get(student, f, &rank_path).await?;
    let timestamp = |field: &str| -> TestResult<time::OffsetDateTime> {
        let value = cached_rank["data"][field]
            .as_str()
            .ok_or_else(|| format!("rank omitted data.{field} timestamp"))?;
        Ok(time::OffsetDateTime::parse(
            value,
            &time::format_description::well_known::Rfc3339,
        )?)
    };
    let remaining =
        (timestamp("cache_expires_at")? - timestamp("server_time")?).max(time::Duration::ZERO);
    let wait = Duration::try_from(remaining)?;
    assert!(
        wait <= Duration::from_secs(5),
        "rank cache window exceeded 5s"
    );
    eprintln!("Waiting {wait:?} for the rank cache window before refreshing");
    tokio::time::sleep(wait).await;
    let rank = get(student, f, &rank_path).await?;
    let rows = rank["data"]["rows"]
        .as_array()
        .ok_or("rank omitted data.rows array")?;
    assert!(!rows.is_empty());
    assert!(rows
        .iter()
        .any(|row| { row["solved_count"].as_u64().is_some_and(|count| count >= 1) }));

    let rejudge = envelope(
        admin
            .post(format!("{}/api/admin/rejudge", f.base_url))
            .json(&json!({"scope": "submission", "submit_id": practice_submit_id})),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(rejudge["data"]["total_count"], 1);
    assert_eq!(rejudge["data"]["failed_count"], 0);
    let (rejudge_task, delivery_tag) = next_task(&mut task_consumer).await?;
    assert_eq!(rejudge_task.submit_id.get(), practice_submit_id);
    assert_eq!(rejudge_task.submission_judge_version, 2);
    assert!(!rejudge_task.cases.is_empty());
    task_consumer.ack(delivery_tag).await?;

    let mut stale = finished_result(&rejudge_task, JudgeStatus::WrongAnswer)?;
    stale.submission_judge_version = 1;
    mq.publish_json(topology::JUDGE_RESULT_QUEUE, &stale)
        .await?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let status = get(
        student,
        f,
        &format!("/api/submissions/{practice_submit_id}/status"),
    )
    .await?;
    assert_eq!(
        status["data"]["status"], 5,
        "stale callback must leave the current rejudge pending"
    );
    assert_pending_counts(&status["data"], rejudge_task.cases.len());
    mq.publish_json(
        topology::JUDGE_RESULT_QUEUE,
        &finished_result(&rejudge_task, JudgeStatus::Accepted)?,
    )
    .await?;
    wait_for_accepted(f, student, practice_submit_id).await?;
    Ok(())
}

fn assert_pending_counts(status: &Value, total: usize) {
    assert_eq!(status["status"], 5);
    assert_eq!(status["completed_cases"], 0);
    assert_eq!(status["passed_cases"], 0);
    assert_eq!(status["total_cases"], total);
}

pub(super) async fn submit(
    f: &Fixture,
    student: &Client,
    problem_id: i64,
    language_id: i64,
    contest_id: Option<i64>,
) -> TestResult<i64> {
    let submission = envelope(
        student
            .post(format!("{}/api/submissions", f.base_url))
            .json(&json!({
                "problem_id": problem_id,
                "language_id": language_id,
                "code": "int main() { return 0; }\n",
                "contest_id": contest_id
            })),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(submission["data"]["status"], 5);
    submission["data"]["submit_id"]
        .as_i64()
        .ok_or_else(|| "submission omitted integer data.submit_id".into())
}

pub(super) async fn next_task(consumer: &mut MqConsumer) -> TestResult<(InternalJudgeTask, u64)> {
    let delivery = tokio::time::timeout(Duration::from_secs(10), consumer.next_delivery())
        .await?
        .ok_or("judge task consumer ended before delivering a task")??;
    let task = MqClient::deserialize::<InternalJudgeTask>(&delivery.data).await?;
    Ok((task, delivery.delivery_tag))
}

pub(super) fn finished_result(
    task: &InternalJudgeTask,
    status: JudgeStatus,
) -> TestResult<InternalJudgeResult> {
    let total_cases = i32::try_from(task.cases.len())?;
    let passed_cases = if status == JudgeStatus::Accepted {
        total_cases
    } else {
        0
    };
    Ok(InternalJudgeResult {
        submit_id: task.submit_id,
        problem_judge_version: task.problem_judge_version,
        submission_judge_version: task.submission_judge_version,
        state: JudgeResultState::Finished,
        status,
        completed_cases: None,
        passed_cases: Some(passed_cases),
        total_cases: Some(total_cases),
        time_ms: Some(10),
        memory_kb: Some(1024),
        judger_node: Some("e2e-mock-judger".to_owned()),
        error_message: None,
        compile_output: None,
        updated_at: time::OffsetDateTime::now_utc().unix_timestamp(),
        cases: task
            .cases
            .iter()
            .map(|case| InternalJudgeCaseResult {
                case_id: case.case_id,
                seq: case.seq,
                status,
                time_ms: 10,
                memory_kb: 1024,
                checker_message: None,
            })
            .collect(),
    })
}

pub(super) async fn wait_for_accepted(f: &Fixture, student: &Client, submit_id: i64) -> TestResult {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let status = get(student, f, &format!("/api/submissions/{submit_id}/status")).await?;
            if status["data"]["status"] == 0 {
                return Ok::<(), Box<dyn std::error::Error>>(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await??;
    Ok(())
}
