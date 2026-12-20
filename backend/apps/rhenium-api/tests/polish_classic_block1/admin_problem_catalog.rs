use super::fixture::{data, Fixture, Node, TestResult, USER};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

const MATCHING: [i64; 4] = [91_010, 91_020, 91_030, 91_040];
const FIXTURE_PASSWORD: &str = "Catalog-fixture-pass-42!";
const AUDIT_FIELDS: [&str; 4] = [
    "created_by_nickname",
    "updated_by_nickname",
    "created_at",
    "updated_at",
];
const CREATED: &str = "2024-01-02T03:04:05Z";
const UPDATED: &str = "2024-02-03T04:05:06Z";

pub(super) async fn check(fixture: &Fixture, admin: &Client, node: &Node) -> TestResult {
    let (owner, tag) = seed(fixture).await?;
    let endpoint = format!("{}/api/admin/problems", node.base);
    assert_eq!(
        Client::new().get(&endpoint).send().await?.status(),
        StatusCode::UNAUTHORIZED
    );
    let user = fixture
        .login_as(node, "catalog_owner", FIXTURE_PASSWORD)
        .await?;
    assert_eq!(
        user.get(&endpoint).send().await?.status(),
        StatusCode::FORBIDDEN
    );

    let query = format!(
        "keyword=Block%201%20filter&created_by={owner}&visibility=1&judge_mode=default&tag_id={tag}"
    );
    let first = data(admin.get(format!("{endpoint}?{query}&page_size=2&page=1"))).await?;
    let second = data(admin.get(format!("{endpoint}?{query}&page_size=2&page=2"))).await?;
    let past_end = data(admin.get(format!("{endpoint}?{query}&page_size=2&page=3"))).await?;
    assert_page(&first, 1, 4, &[MATCHING[3], MATCHING[2]])?;
    assert_page(&second, 2, 4, &[MATCHING[1], MATCHING[0]])?;
    assert_page(&past_end, 3, 4, &[])?;
    let all = data(admin.get(format!("{endpoint}?{query}&page_size=4"))).await?;
    assert_eq!(all["page_size"], 4);
    assert_eq!(all["total"], 4);
    assert_eq!(all["items"].as_array().ok_or("items missing")?.len(), 4);
    let empty = data(admin.get(format!(
        "{endpoint}?keyword=no%20such%20problem&page_size=2"
    )))
    .await?;
    assert_page(&empty, 1, 0, &[])?;

    let history = &second["items"][1];
    assert_eq!(history["created_by_nickname"], "Catalog owner");
    assert_eq!(history["updated_by_nickname"], "Core editor");
    assert_eq!(history["created_at"], CREATED);
    assert_eq!(history["updated_at"], UPDATED);
    assert_eq!(second["items"][0]["updated_by_nickname"], Value::Null);
    assert_eq!(first["items"][1]["updated_by_nickname"], Value::Null);
    let missing_creator = data(admin.get(format!("{endpoint}?keyword=Missing%20creator"))).await?;
    assert_eq!(missing_creator["total"], 1);
    assert_eq!(
        missing_creator["items"][0]["created_by_nickname"],
        Value::Null
    );
    assert_eq!(missing_creator["items"][0]["created_at"], CREATED);

    let testcase_url = format!("{endpoint}/{}/testcases", MATCHING[0]);
    data(admin.post(testcase_url).json(&json!({
        "input_content": "1", "output_content": "1", "sort_order": 0, "is_enabled": true
    })))
    .await?;
    let changed = data(admin.get(format!("{endpoint}?{query}&page_size=2&page=2"))).await?;
    let changed = &changed["items"][1];
    assert_eq!(
        changed["updated_by_nickname"],
        history["updated_by_nickname"]
    );
    assert_eq!(changed["created_at"], history["created_at"]);
    assert_ne!(changed["updated_at"], history["updated_at"]);
    assert_eq!(changed["judge_version"], 2);

    let public = format!("{}/api/problems", node.base);
    let public_query = format!("keyword=Block%201%20filter&tag_id={tag}&page_size=2");
    let public_first = data(user.get(format!("{public}?{public_query}&page=1"))).await?;
    let public_second = data(user.get(format!("{public}?{public_query}&page=2"))).await?;
    let public_third = data(user.get(format!("{public}?{public_query}&page=3"))).await?;
    assert_page(&public_first, 1, 6, &MATCHING[..2])?;
    assert_page(&public_second, 2, 6, &MATCHING[2..])?;
    assert_page(&public_third, 3, 6, &[91_060, 91_070])?;
    for row in public_first["items"]
        .as_array()
        .ok_or("public items are missing")?
    {
        assert_no_audit_fields(row);
    }
    assert_no_audit_fields(&data(user.get(format!("{public}/{}", MATCHING[0]))).await?);
    assert_eq!(
        user.get(format!("{public}/91050")).send().await?.status(),
        StatusCode::FORBIDDEN
    );
    let admin_detail = data(admin.get(format!("{endpoint}/{}", MATCHING[0]))).await?;
    assert_eq!(admin_detail["created_by"], owner);
    assert!(admin_detail.get("created_by_nickname").is_none());
    assert!(admin_detail.get("updated_by_nickname").is_none());

    let openapi = admin
        .get(format!("{}/api-docs/openapi.json", node.base))
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?;
    let list = &openapi["paths"]["/api/admin/problems"]["get"];
    assert_eq!(
        list["security"],
        json!([{"bearer_auth": []}, {"cookie_auth": []}])
    );
    assert_eq!(
        list["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/ApiResponse_AdminProblemPageDto"
    );
    assert_eq!(
        openapi["paths"]["/api/problems"]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"]["$ref"],
        "#/components/schemas/ApiResponse_ProblemPageDto"
    );
    Ok(())
}

pub(super) fn assert_no_audit_fields(row: &Value) {
    for field in AUDIT_FIELDS {
        assert!(row.get(field).is_none(), "unexpected audit field {field}");
    }
}

fn assert_page(body: &Value, page: i64, total: i64, ids: &[i64]) -> TestResult {
    assert_eq!(body["page"], page);
    assert_eq!(body["page_size"], 2);
    assert_eq!(body["total"], total);
    let rows = body["items"].as_array().ok_or("items array is missing")?;
    assert_eq!(rows.len(), ids.len());
    for (row, id) in rows.iter().zip(ids) {
        assert_eq!(row["id"], *id);
    }
    Ok(())
}

async fn seed(fixture: &Fixture) -> TestResult<(i64, i64)> {
    let db = &fixture.db;
    let password = rhenium_auth::hash_password(FIXTURE_PASSWORD.to_owned()).await?;
    let mut users = Vec::new();
    for (username, nickname) in [
        ("catalog_owner", "Catalog owner"),
        ("catalog_editor", "Core editor"),
        ("catalog_blank", " \t "),
    ] {
        users.push(
            sqlx::query_scalar::<_, i64>(
                "INSERT INTO user_account(username,nickname,password_hash,password_initialized)
             VALUES ($1,$2,$3,TRUE) RETURNING id",
            )
            .bind(username)
            .bind(nickname)
            .bind(&password)
            .fetch_one(db)
            .await?,
        );
    }
    let owner = users[0];
    let editor = users[1];
    let blank = users[2];
    let sysadmin: i64 = sqlx::query_scalar("SELECT id FROM user_account WHERE username=$1")
        .bind(USER)
        .fetch_one(db)
        .await?;
    sqlx::query("INSERT INTO user_role(user_id,role_id) SELECT $1,id FROM role WHERE code='user'")
        .bind(owner)
        .execute(db)
        .await?;
    let tag: i64 = sqlx::query_scalar("INSERT INTO tag(name) VALUES ('Block 1 tag') RETURNING id")
        .fetch_one(db)
        .await?;

    for (id, display, creator, modifier, visibility, mode, tagged) in [
        (91_010, "BZ", owner, editor, 1_i16, "default", true),
        (91_020, "BA", owner, blank, 1, "default", true),
        (91_030, "BX", owner, 999_999, 1, "default", true),
        (91_040, "BB", owner, editor, 1, "default", true),
        (91_050, "BC", owner, editor, 2, "default", true),
        (91_060, "BY", owner, editor, 1, "spj", true),
        (91_070, "BD", sysadmin, editor, 1, "default", true),
        (91_080, "BE", owner, editor, 1, "default", false),
        (91_090, "BF", 999_999, editor, 1, "default", false),
    ] {
        let title = if id == 91_090 {
            "Missing creator"
        } else {
            "Block 1 filter"
        };
        sqlx::query("INSERT INTO problem(id,display_id,title,created_by,updated_by,visibility,judge_mode,created_at,updated_at)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8::text::timestamptz,$9::text::timestamptz)")
            .bind(id).bind(display).bind(title).bind(creator).bind(modifier).bind(visibility).bind(mode)
            .bind(CREATED).bind(UPDATED).execute(db).await?;
        if tagged {
            sqlx::query("INSERT INTO problem_tag(problem_id,tag_id) VALUES($1,$2)")
                .bind(id)
                .bind(tag)
                .execute(db)
                .await?;
        }
    }
    Ok((owner, tag))
}
