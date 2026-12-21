use super::*;

fn actor() -> AuthSession {
    AuthSession {
        user_id: UserId::new(1).unwrap(),
        username: "tester".to_owned(),
        roles: vec![],
        perms: vec![],
        login_ip: None,
        login_at: None,
    }
}

fn context() -> RequestContext {
    RequestContext {
        trace_id: "test".to_owned(),
        client_ip: None,
    }
}

fn item(whitelist: Vec<String>) -> dto::BatchIpStrategyImportItem {
    dto::BatchIpStrategyImportItem {
        username: "tester".to_owned(),
        ipv4_mode: IpMode::Whitelist,
        ipv6_mode: IpMode::Whitelist,
        ip_scope: IpScope::All,
        is_enabled: true,
        remark: None,
        expire_at: None,
        whitelist,
    }
}

fn preview(whitelist: Vec<String>) -> dto::BatchIpStrategyParseResponse {
    preview_ip_strategy_import(
        dto::BatchIpStrategyImportRequest {
            items: vec![item(whitelist)],
        },
        vec!["tester".to_owned()],
        HashMap::from([("tester".to_owned(), UserId::new(1).unwrap())]),
    )
}

fn message(error: AppError) -> String {
    match error {
        AppError::Business {
            code: ErrorCode::ValidationFailed,
            message,
            ..
        } => message,
        error => panic!("expected validation rejection before I/O, got {error:?}"),
    }
}

#[sqlx::test]
async fn preview_and_both_write_paths_preserve_the_same_whitelist_errors() {
    let pool = PgPool::connect_lazy("postgresql://unused:unused@127.0.0.1:1/unused").unwrap();
    pool.close().await;
    for (whitelist, expected) in [
        (
            vec!["192.0.2.1".to_owned(); 201],
            "IP 白名单条目不能超过 200 个",
        ),
        (
            vec!["192.0.2.1/24".to_owned()],
            "IP CIDR 格式或网络地址无效",
        ),
    ] {
        let result = preview(whitelist.clone());
        assert_eq!(result.error_count, 1);
        assert_eq!(result.items[0].error.as_deref(), Some(expected));
        let result = update_ip_strategy(
            pool.clone(),
            actor(),
            context(),
            actor().user_id,
            dto::UpsertUserIpStrategyRequest {
                ipv4_mode: IpMode::Whitelist,
                ipv6_mode: IpMode::Whitelist,
                ip_scope: IpScope::All,
                is_enabled: true,
                remark: None,
                expire_at: None,
                whitelist: whitelist.clone(),
                create_only: None,
                expected_updated_at: None,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(message(result), expected);
        let result = import_ip_strategies(
            pool.clone(),
            actor(),
            context(),
            dto::BatchIpStrategyImportRequest {
                items: vec![item(whitelist)],
            },
        )
        .await
        .unwrap_err();
        assert_eq!(message(result), expected);
    }
}

#[test]
fn preview_accepts_two_hundred_entries_and_preserves_canonical_deduplication_order() {
    let whitelist: Vec<String> = (0..200).map(|index| format!("192.0.2.{index}")).collect();
    let result = preview(whitelist);
    assert_eq!(result.valid_count, 1);
    assert_eq!(result.items[0].whitelist.len(), 200);
    let result = preview(vec![
        "192.0.2.1".to_owned(),
        "192.0.2.1/32".to_owned(),
        "2001:db8::1".to_owned(),
        "2001:0db8::1/128".to_owned(),
    ]);
    assert_eq!(result.valid_count, 1);
    assert_eq!(
        result.items[0].whitelist,
        ["192.0.2.1/32", "2001:db8::1/128"]
    );
}
