use super::{
    contest_statistics::{COLLABORATOR, CONTEST, MISSING_ACCOUNT, OWNER, PARTICIPANT, PASSWORD},
    fixture::{data, Fixture, Node, TestResult},
};
use reqwest::{header, Client, StatusCode};
use serde_json::{json, Value};

pub(super) async fn check(
    fixture: &Fixture,
    admin: &Client,
    node: &Node,
    sysadmin: i64,
) -> TestResult {
    let contest = format!("{}/api/admin/contests/{CONTEST}", node.base);
    let summary = format!("{contest}/statistics");
    let students = format!("{summary}/students");
    assert_eq!(
        Client::new().get(&students).send().await?.status(),
        StatusCode::UNAUTHORIZED
    );
    let mut collaborator_client = None;
    for (username, summary_allowed, detail_allowed) in [
        ("stats_participant", false, false),
        ("stats_creator", false, false),
        ("stats_other", false, false),
        ("stats_viewer", true, false),
        ("stats_ungated", false, false),
        ("stats_collab", true, true),
        ("stats_owner", true, true),
        ("stats_global", true, true),
    ] {
        let client = fixture.login_as(node, username, PASSWORD).await?;
        let result = client.get(&summary).send().await?;
        assert_eq!(
            result.status(),
            if summary_allowed {
                StatusCode::OK
            } else {
                StatusCode::FORBIDDEN
            },
            "summary: {username}"
        );
        if summary_allowed {
            let body: Value = result.json().await?;
            assert_eq!(body["data"]["can_view_student_statistics"], detail_allowed);
            assert!(body["data"].get("items").is_none());
        }
        let status = client.get(&students).send().await?.status();
        assert_eq!(
            status,
            if detail_allowed {
                StatusCode::OK
            } else {
                StatusCode::FORBIDDEN
            },
            "detail: {username}"
        );
        if username == "stats_collab" {
            collaborator_client = Some(client);
        }
    }
    let page = read_page(admin, &students).await?;
    assert_eq!(page["page"], 1);
    assert_eq!(page["page_size"], 20);
    assert_eq!(page["total"], 5);
    assert_eq!(page["problem_count"], 2);
    let rows = page["items"].as_array().ok_or("expected student rows")?;
    let fields = [
        "user_id",
        "username",
        "nickname",
        "solved_count",
        "submission_count",
    ];
    for row in rows {
        let object = row.as_object().ok_or("expected student object")?;
        assert_eq!(object.len(), fields.len());
        assert!(fields.iter().all(|field| object.contains_key(*field)));
    }
    assert_eq!(rows[0]["user_id"], OWNER);
    assert_eq!(rows[0]["solved_count"], 2);
    assert_eq!(rows[0]["submission_count"], 4);
    assert_eq!(rows[0]["username"], "stats_owner");
    assert_eq!(rows[0]["nickname"], "stats_owner");
    for (index, id, attempts) in [
        (1, sysadmin, 1),
        (2, COLLABORATOR, 2),
        (3, PARTICIPANT, 0),
        (4, MISSING_ACCOUNT, 2),
    ] {
        assert_eq!(rows[index]["user_id"], id);
        assert_eq!(rows[index]["submission_count"], attempts);
        assert_eq!(rows[index]["solved_count"], 0);
    }
    assert!(rows[4]["nickname"].is_null() && rows[4]["username"].is_null());
    for (page, expected) in [
        (1, &rows[..2]),
        (2, &rows[2..4]),
        (3, &rows[4..]),
        (4, &rows[5..]),
    ] {
        let response = read_page(admin, &format!("{students}?page={page}&page_size=2")).await?;
        assert_eq!(response["total"], 5);
        assert_eq!(response["problem_count"], 2);
        assert_eq!(response["page"], page);
        assert_eq!(response["page_size"], 2);
        assert_eq!(response["items"], json!(expected));
    }
    let missing = format!(
        "{}/api/admin/contests/99999999/statistics/students",
        node.base
    );
    assert_eq!(
        admin.get(missing).send().await?.status(),
        StatusCode::NOT_FOUND
    );

    let rank = data(admin.get(format!("{}/api/contests/{CONTEST}/rank", node.base))).await?;
    let rank_ids: Vec<_> = rank["rows"]
        .as_array()
        .ok_or("rank rows")?
        .iter()
        .map(|row| &row["user_id"])
        .collect();
    for id in [OWNER, COLLABORATOR, sysadmin] {
        assert!(
            !rank_ids.contains(&&json!(id)),
            "hidden official rank ID {id}"
        );
    }
    let collaborator = collaborator_client.ok_or("missing collaborator session")?;
    read_page(&collaborator, &students).await?;
    data(
        admin
            .put(format!("{contest}/collaborators"))
            .json(&json!({"user_ids": []})),
    )
    .await?;
    assert_eq!(
        collaborator.get(&students).send().await?.status(),
        StatusCode::FORBIDDEN
    );
    Ok(())
}

async fn read_page(client: &Client, url: &str) -> TestResult<Value> {
    let response = client.get(url).send().await?;
    assert_eq!(response.status(), StatusCode::OK, "{url}");
    assert_eq!(
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("private, no-store")
    );
    let envelope: Value = response.json().await?;
    assert_eq!(envelope["code"], "OK");
    Ok(envelope["data"].clone())
}
