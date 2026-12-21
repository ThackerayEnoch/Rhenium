use super::*;

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0x60, 0x60, 0x60,
    0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xa5, 0xf6, 0x45, 0x40, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

pub(super) async fn admin_and_issues(f: &Fixture, admin: &Client, student: &Client) -> TestResult {
    let roles = get(admin, f, "/api/admin/roles").await?;
    assert!(!roles["data"]
        .as_array()
        .ok_or("roles data must be an array")?
        .is_empty());
    let permissions = get(admin, f, "/api/admin/permissions").await?;
    assert_eq!(
        permissions["data"]
            .as_array()
            .ok_or("permissions data must be an array")?
            .len(),
        38
    );
    envelope(
        admin
            .post(format!("{}/api/admin/users", f.base_url))
            .json(&json!({
                "username": "e2e_managed",
                "password": "E2e-managed-Password-42!",
                "nickname": "Managed User"
            })),
        StatusCode::CREATED,
    )
    .await?;

    let notice = envelope(
        admin
            .post(format!("{}/api/admin/notices", f.base_url))
            .json(&json!({
                "title": "E2E Notice",
                "content": "Notice body",
                "is_pinned": true,
                "pin_priority": 5,
                "is_visible": true
            })),
        StatusCode::CREATED,
    )
    .await?;
    let notice_id = required_id(&notice)?;
    get(admin, f, "/api/notices").await?;
    envelope(
        admin
            .put(format!("{}/api/admin/notices/{notice_id}", f.base_url))
            .json(&json!({
                "title": "E2E Notice Updated",
                "content": "Updated body",
                "is_pinned": false,
                "pin_priority": 0,
                "is_visible": true
            })),
        StatusCode::OK,
    )
    .await?;

    let issue = envelope(
        student
            .post(format!("{}/api/issues", f.base_url))
            .json(&json!({
                "title": "E2E Issue",
                "description": "Issue body",
                "is_visible": true
            })),
        StatusCode::CREATED,
    )
    .await?;
    let issue_id = required_id(&issue)?;
    get(student, f, "/api/issues").await?;
    get(student, f, "/api/issues").await?;
    envelope(
        admin
            .post(format!("{}/api/issues/{issue_id}/comments", f.base_url))
            .json(&json!({"content": "Admin reply"})),
        StatusCode::CREATED,
    )
    .await?;

    get(admin, f, "/api/system/config").await?;
    let rows = get(admin, f, "/api/admin/system-configs").await?;
    let revision = rows["data"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["key"] == "site.basic"))
        .and_then(|row| row["revision"].as_str())
        .ok_or("site.basic revision missing")?;
    envelope(
        admin
            .put(format!(
                "{}/api/admin/system-configs/site.basic",
                f.base_url
            ))
            .json(&json!({
                "expected_revision": revision,
                "value": {
                    "site_name": "Rhenium E2E",
                    "subtitle": "Online Judge",
                    "footer": "Powered by Rhenium"
                },
                "is_public": true
            })),
        StatusCode::OK,
    )
    .await?;

    let upload = upload_png(f, admin, "site", "site.png").await?;
    let url = upload["data"]["url"]
        .as_str()
        .ok_or("site upload omitted data.url")?;
    assert!(url.starts_with("/api/uploads/site/"));
    let response = admin.get(format!("{}{url}", f.base_url)).send().await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("private, no-store")
    );
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .ok_or("missing content-type")?
            .to_str()?,
        "image/png"
    );
    assert_eq!(
        response
            .headers()
            .get("x-content-type-options")
            .ok_or("missing x-content-type-options")?
            .to_str()?,
        "nosniff"
    );
    assert_eq!(response.bytes().await?.as_ref(), PNG);
    Ok(())
}

pub(super) async fn problem_journey(f: &Fixture, admin: &Client) -> TestResult<(i64, i64, i64)> {
    let languages = get(admin, f, "/api/languages").await?;
    let languages = languages["data"]
        .as_array()
        .ok_or("languages data must be an array")?;
    let practice_language = languages
        .first()
        .and_then(|language| language["id"].as_i64())
        .ok_or("at least one language with an integer id is required")?;
    let contest_language = match languages.get(1) {
        Some(language) => language["id"]
            .as_i64()
            .ok_or("second language id must be an integer")?,
        None => practice_language,
    };
    let tag = envelope(
        admin
            .post(format!("{}/api/admin/tags", f.base_url))
            .json(&json!({
                "name": "e2e-dp",
                "color": "#2563eb",
                "description": "E2E tag",
                "is_enabled": true
            })),
        StatusCode::CREATED,
    )
    .await?;
    let tag_id = required_id(&tag)?;
    let mut problem = json!({
        "title": "Hidden E2E Problem",
        "display_id": "E2E-H1",
        "description": "Hidden",
        "input_desc": "in",
        "output_desc": "out",
        "examples": [{"input": "1 2", "output": "3"}],
        "hint": null,
        "visibility": 2,
        "judge_mode": "default",
        "spj_code": null,
        "spj_language": null,
        "time_limit_ms": 1000,
        "memory_limit_mb": 256,
        "stack_limit_mb": 128,
        "remove_end_blank": true,
        "code_share": true,
        "open_case_result": true,
        "language_ids": [practice_language, contest_language],
        "tag_ids": [tag_id]
    });
    let hidden = envelope(
        admin
            .post(format!("{}/api/admin/problems", f.base_url))
            .json(&problem),
        StatusCode::CREATED,
    )
    .await?;
    let hidden_id = required_id(&hidden)?;
    let response = f
        .client
        .get(format!("{}/api/problems/{hidden_id}", f.base_url))
        .send()
        .await?;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    problem["title"] = json!("Public E2E Problem");
    problem["display_id"] = json!("E2E-P1");
    problem["visibility"] = json!(1);
    let public = envelope(
        admin
            .post(format!("{}/api/admin/problems", f.base_url))
            .json(&problem),
        StatusCode::CREATED,
    )
    .await?;
    let problem_id = required_id(&public)?;
    get(admin, f, "/api/problems").await?;
    let detail = get(admin, f, &format!("/api/problems/{problem_id}")).await?;
    for field in [
        "is_solved",
        "wa_count",
        "tle_count",
        "mle_count",
        "re_count",
    ] {
        assert!(
            detail["data"].get(field).is_some(),
            "problem detail omitted {field}"
        );
    }
    let admin_problems = get(admin, f, "/api/admin/problems").await?;
    let problem_ids = admin_problems["data"]["items"]
        .as_array()
        .ok_or("admin problem list omitted data.items")?
        .iter()
        .map(|problem| {
            problem["id"]
                .as_i64()
                .ok_or("problem id must be an integer")
        })
        .collect::<Result<Vec<_>, _>>()?;
    assert!(
        problem_ids.len() >= 2,
        "admin problem list must contain at least two problems"
    );
    assert!(
        problem_ids.windows(2).all(|pair| pair[0] > pair[1]),
        "admin problem list must be ordered by strictly descending id"
    );
    assert!(problem_ids.contains(&problem_id));
    let upload = upload_png(f, admin, "problem", "problem.png").await?;
    assert!(upload["data"]["url"]
        .as_str()
        .ok_or("problem upload omitted data.url")?
        .starts_with("/api/uploads/problem/"));

    let testcase_path = format!("/api/admin/problems/{problem_id}/testcases");
    let testcase = envelope(
        admin
            .post(format!("{}{testcase_path}", f.base_url))
            .json(&json!({
                "input_content": "1 2\n",
                "output_content": "3\n",
                "input_file": "1.in",
                "output_file": "1.out",
                "sort_order": 1,
                "is_enabled": true
            })),
        StatusCode::CREATED,
    )
    .await?;
    let case_id = required_id(&testcase)?;
    get(admin, f, &testcase_path).await?;
    get(admin, f, &format!("{testcase_path}/{case_id}")).await?;
    let download = admin
        .get(format!(
            "{}{testcase_path}/{case_id}/download?side=in",
            f.base_url
        ))
        .send()
        .await?;
    assert_eq!(download.status(), StatusCode::OK);
    assert_eq!(download.text().await?, "1 2\n");
    let export = admin
        .get(format!("{}{testcase_path}/export", f.base_url))
        .send()
        .await?;
    assert_eq!(export.status(), StatusCode::OK);
    assert!(export.bytes().await?.starts_with(b"PK\x03\x04"));
    Ok((problem_id, practice_language, contest_language))
}

pub(super) async fn contest_journey(
    f: &Fixture,
    admin: &Client,
    student: &Client,
    problem_id: i64,
    contest_language: i64,
) -> TestResult<i64> {
    let now = time::OffsetDateTime::now_utc();
    let start = (now - time::Duration::minutes(5))
        .format(&time::format_description::well_known::Rfc3339)?;
    let end = (now + time::Duration::minutes(60))
        .format(&time::format_description::well_known::Rfc3339)?;
    let contest = envelope(
        admin
            .post(format!("{}/api/admin/contests", f.base_url))
            .json(&json!({
                "title": "E2E Running Contest",
                "description": "Live E2E",
                "access_mode": "public",
                "password": null,
                "start_time": start,
                "end_time": end,
                "is_visible": true,
                "hide_admin_in_rank": false,
                "code_share": true,
                "open_case_result": true,
                "language_ids": [contest_language],
                "problems": [{
                    "problem_id": problem_id,
                    "display_seq": 0,
                    "time_limit_ms": 1500,
                    "memory_limit_mb": 256,
                    "stack_limit_mb": 128
                }],
                "collaborator_ids": [],
                "participant_ids": []
            })),
        StatusCode::CREATED,
    )
    .await?;
    let contest_id = required_id(&contest)?;
    let contest_path = format!("/api/contests/{contest_id}");
    get(student, f, "/api/contests").await?;
    envelope(
        student
            .post(format!("{}{contest_path}/join", f.base_url))
            .json(&json!({})),
        StatusCode::OK,
    )
    .await?;
    get(student, f, &format!("{contest_path}/problems")).await?;
    get(student, f, &format!("{contest_path}/problems/0")).await?;
    envelope(
        admin
            .post(format!(
                "{}/api/admin/contests/{contest_id}/announcements",
                f.base_url
            ))
            .json(&json!({"title": "E2E Ann", "content": "Start!"})),
        StatusCode::CREATED,
    )
    .await?;
    get(student, f, &format!("{contest_path}/announcements")).await?;
    let clarification = envelope(
        student
            .post(format!("{}{contest_path}/clarifications", f.base_url))
            .json(&json!({"title": "Question", "content": "Sample?", "problem_seq": 0})),
        StatusCode::CREATED,
    )
    .await?;
    let thread_id = clarification
        .pointer("/data/thread/id")
        .and_then(Value::as_i64)
        .ok_or("clarification omitted integer data.thread.id")?;
    envelope(
        admin
            .post(format!(
                "{}{contest_path}/clarifications/{thread_id}/messages",
                f.base_url
            ))
            .json(&json!({"content": "Yes!"})),
        StatusCode::CREATED,
    )
    .await?;
    get(student, f, &format!("{contest_path}/rank")).await?;
    get(
        admin,
        f,
        &format!("/api/admin/contests/{contest_id}/statistics"),
    )
    .await?;
    Ok(contest_id)
}

async fn upload_png(
    f: &Fixture,
    admin: &Client,
    category: &str,
    filename: &str,
) -> TestResult<Value> {
    let boundary = format!("rhenium-e2e-{}", Uuid::new_v4().simple());
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: image/png\r\n\r\n"
    ).into_bytes();
    body.extend_from_slice(PNG);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    envelope(
        admin
            .post(format!("{}/api/admin/uploads/{category}", f.base_url))
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body),
        StatusCode::CREATED,
    )
    .await
}
