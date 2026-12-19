use super::*;
use crate::catalog::{shared_keys, Catalog};
use reqwest::Method;
use rhenium_core::InternalJudgeTask;
use rhenium_infra::mq::{topology, MqConsumer};

const FILE_CONTENT: &str = "Block3 testcase contents that must stay on disk";
const REPLACED_CONTENT: &str = "Block3 replacement contents that must stay on disk";

pub(super) async fn add_case(client: &Client, node: &Node, pid: i64, sort: i32) -> TestResult<i64> {
    required_id(
        &send(
            client,
            Method::POST,
            &node.base,
            &format!("/api/admin/problems/{pid}/testcases"),
            json!({
                "input_content": FILE_CONTENT,
                "output_content": FILE_CONTENT,
                "sort_order": sort,
                "is_enabled": true
            }),
            StatusCode::CREATED,
        )
        .await?,
    )
}

async fn submission(
    client: &Client,
    base: &str,
    pid: i64,
    language: i64,
    contest: Option<i64>,
) -> TestResult<Value> {
    send(
        client,
        Method::POST,
        base,
        "/api/submissions",
        payload(pid, language, contest),
        StatusCode::OK,
    )
    .await
}

fn payload(pid: i64, language: i64, contest: Option<i64>) -> Value {
    json!({"problem_id":pid,"language_id":language,"contest_id":contest,"code":"int main() { return 0; }"})
}

async fn receive(consumer: &mut MqConsumer) -> TestResult<InternalJudgeTask> {
    let delivery = tokio::time::timeout(REQUEST_TIMEOUT, consumer.next_delivery())
        .await?
        .ok_or("judge task consumer closed")??;
    let task = MqClient::deserialize(&delivery.data).await?;
    consumer.ack(delivery.delivery_tag).await?;
    Ok(task)
}

pub(super) async fn submit_and_receive(
    fixture: &Fixture,
    client: &Client,
    node: &Node,
    data: &Catalog,
    contest: Option<i64>,
) -> TestResult<InternalJudgeTask> {
    // A separate connection guarantees that a previous one-shot consumer has detached.
    let mq = fixture.mq().await?;
    let mut consumer = mq
        .consume(topology::JUDGE_TASK_QUEUE, "block3_single")
        .await?;
    let result = submission(client, &node.base, data.problem, data.language, contest).await?;
    let task = receive(&mut consumer).await?;
    mq.connection()
        .close(200, "Block 3 single delivery complete".into())
        .await?;
    assert_eq!(result["data"]["submit_id"], task.submit_id.get());
    Ok(task)
}

pub(super) async fn run(fixture: &mut Fixture) -> TestResult {
    let a = fixture
        .start_node("judge-a", true, "http://127.0.0.1:0")
        .await?;
    let b = fixture
        .start_node("judge-b", true, "http://127.0.0.1:0")
        .await?;
    let admin = admin(fixture, &a).await?;
    let data = Catalog::create(fixture, &a, &admin, &[]).await?;
    let other = data.second_contest(&a, &admin).await?;
    let mq = fixture.mq().await?;
    let db = fixture.db().await?;
    let url = format!("/api/admin/problems/{}/testcases", data.problem);

    rejected(
        admin
            .post(format!("{}/api/submissions", b.base))
            .json(&payload(data.problem, data.language, None)),
        StatusCode::NOT_FOUND,
        "PROBLEM_TESTCASE_MISSING",
    )
    .await?;
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM submission")
        .fetch_one(&db)
        .await?;
    assert_eq!(rows, 0);
    let version = sqlx::query_scalar::<_, i64>("SELECT judge_version FROM problem WHERE id=$1")
        .bind(data.problem)
        .fetch_one(&db)
        .await?;

    let first = add_case(&admin, &a, data.problem, 10).await?;
    {
        let mut consumer = mq
            .consume(topology::JUDGE_TASK_QUEUE, "block3_parallel")
            .await?;
        let contests = [None, Some(data.contest), Some(other)];
        let responses = burst(36, |i| {
            let base = if i % 2 == 0 {
                a.base.clone()
            } else {
                b.base.clone()
            };
            let client = admin.clone();
            let contest = contests[i % 3];
            let (pid, lang) = (data.problem, data.language);
            async move { submission(&client, &base, pid, lang, contest).await }
        })
        .await?;
        let mut ids = responses
            .iter()
            .filter_map(|value| value["data"]["submit_id"].as_i64())
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(ids.len(), 36);
        let mut counts = [0; 3];
        for _ in 0..36 {
            let task = receive(&mut consumer).await?;
            assert!(ids.remove(&task.submit_id.get()));
            assert_eq!(task.problem_judge_version, version + 1);
            assert_eq!(task.cases.len(), 1);
            assert_eq!(task.cases[0].case_id, first);
            let (index, expected) = match task.contest_id.map(|id| id.get()) {
                None => (0, (1000, 128, 64)),
                Some(id) if id == data.contest => (1, (2100, 256, 128)),
                Some(id) if id == other => (2, (3200, 384, 160)),
                _ => return Err("unexpected contest in judge task".into()),
            };
            assert_eq!(
                (
                    task.time_limit_ms,
                    task.memory_limit_mb,
                    task.stack_limit_mb
                ),
                expected
            );
            counts[index] += 1;
        }
        assert_eq!(counts, [12; 3]);
        mq.connection()
            .close(200, "Block 3 parallel deliveries complete".into())
            .await?;
    }
    for family in ["prob_judge", "prob_tc"] {
        assert_loaders(
            &[&a, &b],
            &format!("{family}:{}:jv{}\"", data.problem, version + 1),
            1,
        )
        .await?;
    }

    let second = add_case(&admin, &a, data.problem, 20).await?;
    let task = submit_and_receive(fixture, &admin, &b, &data, None).await?;
    assert_eq!(task.problem_judge_version, version + 2);
    assert_eq!(case_ids(&task), [first, second]);

    send(
        &admin,
        Method::PUT,
        &a.base,
        &format!("{url}/{second}"),
        json!({"sort_order": 5}),
        StatusCode::OK,
    )
    .await?;
    let task = submit_and_receive(fixture, &admin, &b, &data, None).await?;
    assert_eq!(task.problem_judge_version, version + 3);
    assert_eq!(case_ids(&task), [second, first]);
    assert_eq!(task.cases[0].seq, 1);
    assert_eq!(task.cases[1].seq, 2);

    let old_input = task.cases[0].input_file.clone();
    let replacement = multipart(
        admin.put(format!("{}{url}/{second}/files", a.base)),
        "input_file",
        "replacement.in",
        "text/plain",
        REPLACED_CONTENT.as_bytes(),
    );
    let replaced = envelope(replacement, StatusCode::OK).await?;
    let task = submit_and_receive(fixture, &admin, &b, &data, None).await?;
    assert_eq!(task.problem_judge_version, version + 4);
    assert_eq!(case_ids(&task), [second, first]);
    assert_eq!(task.cases[0].input_file, old_input);
    assert_eq!(task.cases[0].input_file, replaced["data"]["input_file"]);
    let preview = get(&admin, &a.base, &format!("{url}/{second}")).await?;
    assert_eq!(preview["data"]["input_content"], REPLACED_CONTENT);

    envelope(
        admin.delete(format!("{}{url}/{second}", a.base)),
        StatusCode::OK,
    )
    .await?;
    let task = submit_and_receive(fixture, &admin, &b, &data, None).await?;
    assert_eq!(task.problem_judge_version, version + 5);
    assert_eq!(case_ids(&task), [first]);

    let directory = fixture.data_dir.join("archive");
    tokio::fs::create_dir(&directory).await?;
    let names = ["archive.in".to_string(), "archive.out".to_string()];
    for name in &names {
        tokio::fs::write(directory.join(name), FILE_CONTENT).await?;
    }
    let zip = tokio::task::spawn_blocking(move || {
        rhenium_problem::testcase::export_zip(&directory, names)
    })
    .await??;
    let archive = multipart(
        admin.post(format!("{}{url}/upload?mode=append", a.base)),
        "file",
        "examples.zip",
        "application/zip",
        &zip,
    );
    let imported = envelope(archive, StatusCode::OK).await?;
    let imported_id = imported["data"][0]["id"]
        .as_i64()
        .ok_or("missing archived testcase id")?;
    let task = submit_and_receive(fixture, &admin, &b, &data, None).await?;
    assert_eq!(task.problem_judge_version, version + 6);
    assert_eq!(case_ids(&task), [first, imported_id]);
    assert_eq!(task.cases[1].input_file, "archive.in");
    assert_eq!(task.cases[1].output_file, "archive.out");

    let mut redis = fixture.redis().await?;
    for family in ["prob_judge", "prob_tc"] {
        for key in shared_keys(fixture, &format!("{family}:{}:", data.problem)).await? {
            let raw: String = redis::cmd("GET").arg(&key).query_async(&mut redis).await?;
            assert!(
                !raw.contains(FILE_CONTENT) && !raw.contains(REPLACED_CONTENT),
                "{key}"
            );
            let envelope: Value = serde_json::from_str(&raw)?;
            let value = &envelope["entry"]["value"];
            if family == "prob_tc" {
                for case in value.as_array().ok_or("invalid testcase cache payload")? {
                    assert_eq!(
                        case.as_object().ok_or("invalid testcase cache item")?.len(),
                        4
                    );
                    assert!(case.get("input_file").is_some() && case.get("output_file").is_some());
                }
            } else {
                for excluded in ["visibility", "contest_id", "compile_command", "language_id"] {
                    assert!(value.get(excluded).is_none(), "{excluded} in {key}");
                }
            }
        }
    }
    Ok(())
}

fn case_ids(task: &InternalJudgeTask) -> Vec<i64> {
    task.cases.iter().map(|case| case.case_id).collect()
}

fn multipart(
    request: reqwest::RequestBuilder,
    name: &str,
    filename: &str,
    media_type: &str,
    contents: &[u8],
) -> reqwest::RequestBuilder {
    let boundary = format!("rhenium-block3-{}", Uuid::new_v4());
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {media_type}\r\n\r\n",
    ).into_bytes();
    body.extend_from_slice(contents);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    request
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
}
