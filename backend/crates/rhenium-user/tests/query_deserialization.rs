use axum::extract::{rejection::QueryRejection, Query};
use axum::http::{StatusCode, Uri};
use rhenium_user::admin::dto::AdminUserListQuery;
use rhenium_user::issue::dto::IssueListQuery;
use rhenium_user::security::dto::{LoginLogQuery, OnlineUsersQuery};
use serde::de::DeserializeOwned;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn extract<T: DeserializeOwned>(uri: &str) -> Result<T, Box<dyn std::error::Error>> {
    let Query(query) = Query::try_from_uri(&uri.parse()?)?;
    Ok(query)
}

#[test]
fn admin_users_extract_numeric_pagination_and_keyword() -> TestResult {
    let query =
        extract::<AdminUserListQuery>("/api/admin/users?page=2&page_size=15&keyword=alice")?;
    let page = query.page_query().validate()?;
    assert_eq!((page.page, page.page_size, page.offset), (2, 15, 15));
    assert_eq!(query.keyword.as_deref(), Some("alice"));

    let page = extract::<AdminUserListQuery>("/api/admin/users")?
        .page_query()
        .validate()?;
    assert_eq!((page.page, page.page_size), (1, 20));
    Ok(())
}

#[test]
fn online_users_extract_numeric_pagination() -> TestResult {
    let page = extract::<OnlineUsersQuery>("/api/admin/online-users?page=3&page_size=10")?
        .page_query()
        .validate()?;
    assert_eq!((page.page, page.page_size, page.offset), (3, 10, 20));

    let page = extract::<OnlineUsersQuery>("/api/admin/online-users")?
        .page_query()
        .validate()?;
    assert_eq!((page.page, page.page_size), (1, 20));
    Ok(())
}

#[test]
fn login_logs_extract_cursor_and_boolean_filters() -> TestResult {
    let query = extract::<LoginLogQuery>(
        "/api/admin/login-logs?cursor=3000000000&size=10&is_success=false&username=alice&ip=127.0.0.1",
    )?;
    let page = query.cursor_query().validate()?;
    assert_eq!((page.cursor, page.size), (Some(3_000_000_000), 10));
    assert_eq!(query.is_success, Some(false));
    assert_eq!(query.username.as_deref(), Some("alice"));
    assert_eq!(query.ip.as_deref(), Some("127.0.0.1"));

    let query = extract::<LoginLogQuery>("/api/admin/login-logs?size=50&is_success=true")?;
    assert_eq!(query.cursor_query().validate()?.size, 50);
    assert_eq!(query.is_success, Some(true));

    let query = extract::<LoginLogQuery>("/api/admin/login-logs")?;
    let page = query.cursor_query().validate()?;
    assert_eq!((page.cursor, page.size), (None, 20));
    assert_eq!(query.is_success, None);
    Ok(())
}

#[test]
fn admin_query_extractors_reject_unknown_parameters() -> TestResult {
    let users: Uri = "/api/admin/users?unknown=1".parse()?;
    let online: Uri = "/api/admin/online-users?unknown=1".parse()?;
    let logs: Uri = "/api/admin/login-logs?unknown=1".parse()?;
    for rejection in [
        Query::<AdminUserListQuery>::try_from_uri(&users).err(),
        Query::<OnlineUsersQuery>::try_from_uri(&online).err(),
        Query::<LoginLogQuery>::try_from_uri(&logs).err(),
    ] {
        assert_eq!(
            rejection.as_ref().map(QueryRejection::status),
            Some(StatusCode::BAD_REQUEST)
        );
    }
    Ok(())
}

#[test]
fn extracted_admin_queries_reject_out_of_range_pagination() -> TestResult {
    for query in [
        "page=0",
        "page_size=0",
        "page_size=101",
        "page=4294967295&page_size=100",
    ] {
        let users = extract::<AdminUserListQuery>(&format!("/api/admin/users?{query}"))?;
        let online = extract::<OnlineUsersQuery>(&format!("/api/admin/online-users?{query}"))?;
        assert!(users.page_query().validate().is_err(), "{query}");
        assert!(online.page_query().validate().is_err(), "{query}");
    }
    for query in ["cursor=0", "cursor=-1", "size=9", "size=51"] {
        let logs = extract::<LoginLogQuery>(&format!("/api/admin/login-logs?{query}"))?;
        assert!(logs.cursor_query().validate().is_err(), "{query}");
    }
    Ok(())
}

#[test]
fn issue_query_defaults_and_parses_exclude_closed() -> TestResult {
    let Query(defaults) = Query::<IssueListQuery>::try_from_uri(&"/api/issues".parse()?)?;
    assert_eq!(defaults.exclude_closed, None);
    let Query(query) = Query::<IssueListQuery>::try_from_uri(
        &"/api/issues?status=4&exclude_closed=true".parse()?,
    )?;
    assert_eq!(query.status, Some(4));
    assert_eq!(query.exclude_closed, Some(true));
    Ok(())
}
