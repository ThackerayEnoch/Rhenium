use super::dto;
use crate::audit::{record_operation_log, OperationLog};
use crate::ip_policy::{load_strategy_snapshot, parse_whitelist};
#[cfg(test)]
use crate::ip_policy::{IpMode, IpScope};
use crate::shared::{escape_like_pattern, validation_error};
use rhenium_auth::authz::tx_check;
use rhenium_auth::{AuthSession, SessionStore};
use rhenium_core::{
    AppError, AppResult, CursorPageData, ErrorCode, RequestContext, UserId, UtcDateTime,
};
use rhenium_infra::db::{bump_cache_epoch, enqueue_session_revocations, in_transaction, PgPool};
use std::collections::HashMap;

fn validate_remark(value: Option<&str>) -> AppResult<()> {
    if value.is_some_and(|v| v.chars().count() > 255 || v.chars().any(char::is_control)) {
        Err(validation_error("备注长度或格式无效"))
    } else {
        Ok(())
    }
}

pub(super) async fn list_online_users(
    pool: PgPool,
    sessions: SessionStore,
    query: dto::OnlineUsersQuery,
) -> AppResult<dto::OnlineUsersPageDto> {
    let page = query.page_query().validate()?;
    let result = sessions.list_online_sessions(page).await?;
    let mut ids: Vec<_> = result
        .items
        .iter()
        .map(|entry| entry.session.user_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let nicknames: HashMap<UserId, String> = if ids.is_empty() {
        HashMap::new()
    } else {
        sqlx::query_as("SELECT id, nickname FROM user_account WHERE id = ANY($1)")
            .bind(&ids)
            .fetch_all(&pool)
            .await
            .map_err(AppError::internal)?
            .into_iter()
            .collect()
    };
    let items = result
        .items
        .into_iter()
        .map(|entry| dto::OnlineUserDto {
            user_id: entry.session.user_id,
            nickname: nicknames
                .get(&entry.session.user_id)
                .cloned()
                .unwrap_or_else(|| entry.session.username.clone()),
            username: entry.session.username,
            roles: entry.session.roles,
            login_ip: entry.session.login_ip,
            login_at: entry
                .session
                .login_at
                .and_then(|value| UtcDateTime::from_unix_timestamp(value).ok()),
            expires_at: UtcDateTime::from_unix_timestamp(entry.expires_at_unix)
                .unwrap_or_else(|_| UtcDateTime::now()),
            ttl_secs: entry.ttl_secs,
        })
        .collect();
    Ok(dto::OnlineUsersPageDto {
        items,
        total: result.total as i64,
        page: page.page,
        page_size: page.page_size,
        total_pages: result
            .total
            .div_ceil(u64::from(page.page_size))
            .min(u64::from(u32::MAX)) as u32,
        online_admin_count: result.online_admin_count as i64,
        token_ttl_secs: result.token_ttl_secs,
    })
}

pub(super) async fn kick_online_user(
    pool: PgPool,
    sessions: SessionStore,
    actor: AuthSession,
    context: RequestContext,
    user_id: UserId,
) -> AppResult<serde_json::Value> {
    let client_ip = context.client_ip;
    let ip = client_ip.map(|value| value.to_string());
    let epoch = in_transaction(&pool, move |tx| {
        Box::pin(async move {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM user_account WHERE id=$1 FOR UPDATE)",
            )
            .bind(user_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(AppError::internal)?;
            if !exists {
                return Err(AppError::biz(ErrorCode::UserNotFound, "用户不存在"));
            }
            tx_check::require(tx, &actor, rhenium_auth::perm::ONLINE_DELETE).await?;
            let epoch = bump_cache_epoch(tx, "user_session", user_id.get()).await?;
            enqueue_session_revocations(tx, &[(user_id.get(), epoch)]).await?;
            record_operation_log(
                tx,
                OperationLog {
                    user_id: actor.user_id,
                    op_type: "DELETE",
                    target_type: Some("online_session"),
                    target_id: Some(user_id.get()),
                    summary: Some("踢出在线用户"),
                    detail: None,
                    ip_address: ip.as_deref(),
                    is_success: true,
                },
            )
            .await?;
            Ok(epoch)
        })
    })
    .await?;
    sessions
        .try_complete_session_revocation(user_id, epoch)
        .await;
    Ok(serde_json::Value::Null)
}

pub(super) async fn list_login_logs(
    pool: PgPool,
    query: dto::LoginLogQuery,
) -> AppResult<CursorPageData<dto::LoginLogDto>> {
    let page = query.cursor_query().validate()?;
    let username = query
        .username
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(escape_like_pattern);
    let ip = query
        .ip
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(escape_like_pattern);
    let username = username.map(|value| format!("%{value}%"));
    let ip = ip.map(|value| format!("%{value}%"));
    let rows=sqlx::query_as::<_,dto::LoginLogDto>("SELECT id,user_id,username,ip,is_success,failure_reason,user_agent,created_at FROM login_log WHERE ($1::text IS NULL OR username ILIKE $1 ESCAPE E'\\\\') AND ($2::text IS NULL OR ip ILIKE $2 ESCAPE E'\\\\') AND ($3::bool IS NULL OR is_success=$3) AND ($4::bigint IS NULL OR id<$4) ORDER BY id DESC LIMIT $5")
        .bind(username).bind(ip).bind(query.is_success).bind(page.cursor).bind(i64::from(page.size)+1).fetch_all(&pool).await.map_err(AppError::internal)?;
    Ok(CursorPageData::from_fetched(rows, page.size, |row| row.id))
}

pub(super) async fn login_log_stats(pool: PgPool) -> AppResult<dto::LoginLogStatsDto> {
    let (success,failure):(i64,i64)=sqlx::query_as("SELECT COUNT(*) FILTER (WHERE is_success),COUNT(*) FILTER (WHERE NOT is_success) FROM login_log WHERE created_at >= date_trunc('day', NOW() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'").fetch_one(&pool).await.map_err(AppError::internal)?;
    Ok(dto::LoginLogStatsDto {
        success_count: success as u64,
        failure_count: failure as u64,
        total_count: (success + failure) as u64,
    })
}

pub(super) async fn get_ip_strategy(pool: PgPool, id: UserId) -> AppResult<dto::IpStrategyDto> {
    match load_strategy_snapshot(&pool, id).await? {
        Some(snapshot) => snapshot.into_dto(),
        None => Err(AppError::biz(ErrorCode::UserNotFound, "用户不存在")),
    }
}

pub(super) async fn update_ip_strategy(
    pool: PgPool,
    actor: AuthSession,
    context: RequestContext,
    id: UserId,
    request: dto::UpsertUserIpStrategyRequest,
) -> AppResult<dto::IpStrategyDto> {
    let create_only = request.create_only.unwrap_or(false);
    if create_only && request.expected_updated_at.is_some() {
        return Err(validation_error("仅新建条件不能与版本条件同时使用"));
    }
    let parsed = parse_whitelist(&request.whitelist)?;
    let whitelist: Vec<String> = parsed.iter().map(ToString::to_string).collect();
    let ip_types: Vec<&str> = parsed.iter().map(|cidr| cidr.ip_type()).collect();
    validate_remark(request.remark.as_deref())?;
    let ip = context.client_ip.map(|value| value.to_string());
    let actor_id = actor.user_id;
    in_transaction(&pool, move |tx| Box::pin(async move {
        let user: Option<UserId> = sqlx::query_scalar("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
            .bind(id).fetch_optional(&mut **tx).await.map_err(AppError::internal)?;
        if user.is_none() { return Err(AppError::biz(ErrorCode::UserNotFound, "用户不存在")); }
        tx_check::require(tx, &actor, rhenium_auth::perm::WHITELIST_MANAGE).await?;
        let before = load_strategy_snapshot(&mut **tx, id).await?
            .ok_or_else(|| AppError::internal("Locked user disappeared"))?;
        let version = before.updated_at;
        if (create_only && version.is_some())
            || request.expected_updated_at.is_some_and(|expected| Some(expected) != version)
        {
            return Err(AppError::biz(ErrorCode::IpStrategyVersionConflict, "IP 策略已变更，请刷新后重新确认"));
        }
        sqlx::query("INSERT INTO user_ip_strategy(user_id,ipv4_mode,ipv6_mode,ip_scope,is_enabled,remark,created_by,expire_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT(user_id) DO UPDATE SET ipv4_mode=EXCLUDED.ipv4_mode,ipv6_mode=EXCLUDED.ipv6_mode,ip_scope=EXCLUDED.ip_scope,is_enabled=EXCLUDED.is_enabled,remark=EXCLUDED.remark,created_by=EXCLUDED.created_by,expire_at=EXCLUDED.expire_at")
            .bind(id).bind(request.ipv4_mode.as_db_str()).bind(request.ipv6_mode.as_db_str()).bind(request.ip_scope.as_db_str()).bind(request.is_enabled).bind(&request.remark).bind(actor_id).bind(request.expire_at).execute(&mut **tx).await.map_err(AppError::internal)?;
        if before.whitelist != whitelist {
            sqlx::query("DELETE FROM user_ip_whitelist WHERE user_id=$1").bind(id).execute(&mut **tx).await.map_err(AppError::internal)?;
            sqlx::query("INSERT INTO user_ip_whitelist(user_id,ip_cidr,ip_type) SELECT $1,unnest($2::text[]),unnest($3::text[])")
                .bind(id).bind(&whitelist).bind(&ip_types).execute(&mut **tx).await.map_err(AppError::internal)?;
        }
        let after = load_strategy_snapshot(&mut **tx, id).await?
            .ok_or_else(|| AppError::internal("Updated strategy disappeared"))?;
        if after.updated_at == version {
            return Err(AppError::biz(ErrorCode::IpStrategyVersionConflict, "IP 策略版本冲突，请刷新后重新确认"));
        }
        record_operation_log(tx,OperationLog{user_id:actor_id,op_type:"UPDATE",target_type:Some("user_ip_strategy"),target_id:Some(id.get()),summary:Some("更新用户 IP 策略"),detail:None,ip_address:ip.as_deref(),is_success:true}).await?;
        after.into_dto()
    })).await
}

impl crate::ip_policy::StrategySnapshot {
    fn into_dto(self) -> AppResult<dto::IpStrategyDto> {
        let policy = self.policy()?;
        Ok(dto::IpStrategyDto {
            ipv4_mode: policy.ipv4_mode,
            ipv6_mode: policy.ipv6_mode,
            ip_scope: policy.ip_scope,
            is_enabled: policy.is_enabled,
            expire_at: policy.expire_at,
            remark: self.remark,
            whitelist: self.whitelist,
            updated_at: self.updated_at,
        })
    }
}

pub(super) async fn parse_ip_strategy_import(
    pool: PgPool,
    request: dto::BatchIpStrategyImportRequest,
) -> AppResult<dto::BatchIpStrategyParseResponse> {
    if !(1..=500).contains(&request.items.len()) {
        return Err(validation_error("导入条数必须为 1 至 500"));
    }
    let usernames: Vec<String> = request
        .items
        .iter()
        .map(|item| {
            crate::auth::normalize_and_validate_username(&item.username)
                .unwrap_or_else(|_| item.username.trim().to_ascii_lowercase())
        })
        .collect();
    let found: Vec<(UserId, String)> =
        sqlx::query_as("SELECT id,username FROM user_account WHERE username=ANY($1)")
            .bind(&usernames)
            .fetch_all(&pool)
            .await
            .map_err(AppError::internal)?;
    let ids: HashMap<String, UserId> = found.into_iter().map(|(id, name)| (name, id)).collect();
    Ok(preview_ip_strategy_import(request, usernames, ids))
}

fn preview_ip_strategy_import(
    request: dto::BatchIpStrategyImportRequest,
    usernames: Vec<String>,
    ids: HashMap<String, UserId>,
) -> dto::BatchIpStrategyParseResponse {
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::with_capacity(request.items.len());
    for (item, username) in request.items.into_iter().zip(usernames) {
        let id = ids.get(&username).copied();
        let duplicate = !seen.insert(username.clone());
        let cidrs = parse_whitelist(&item.whitelist);
        let mut errors = Vec::new();
        if crate::auth::normalize_and_validate_username(&item.username).is_err() {
            errors.push("用户名格式无效".to_owned());
        }
        if duplicate {
            errors.push("批次内用户名重复".to_owned());
        }
        if id.is_none() {
            errors.push("用户不存在".to_owned());
        }
        if validate_remark(item.remark.as_deref()).is_err() {
            errors.push("备注格式无效".to_owned());
        }
        let whitelist = match cidrs {
            Ok(cidrs) => cidrs.iter().map(ToString::to_string).collect(),
            Err(error) => {
                errors.push(match error {
                    AppError::Business { message, .. } => message,
                    error => error.to_string(),
                });
                Vec::new()
            }
        };
        items.push(dto::BatchIpStrategyParsedItemDto {
            username,
            user_id: id,
            ipv4_mode: item.ipv4_mode,
            ipv6_mode: item.ipv6_mode,
            ip_scope: item.ip_scope,
            is_enabled: item.is_enabled,
            remark: item.remark,
            expire_at: item.expire_at,
            whitelist,
            error: (!errors.is_empty()).then(|| errors.join("; ")),
        });
    }
    let error_count = items.iter().filter(|item| item.error.is_some()).count();
    dto::BatchIpStrategyParseResponse {
        valid_count: items.len() - error_count,
        error_count,
        items,
    }
}

pub(super) async fn import_ip_strategies(
    pool: PgPool,
    actor: AuthSession,
    context: RequestContext,
    request: dto::BatchIpStrategyImportRequest,
) -> AppResult<dto::BatchIpStrategyImportResponse> {
    let client_ip = context.client_ip;
    if !(1..=500).contains(&request.items.len()) {
        return Err(validation_error("导入条数必须为 1 至 500"));
    }
    let usernames: Vec<String> = request
        .items
        .iter()
        .map(|item| crate::auth::normalize_and_validate_username(&item.username))
        .collect::<AppResult<_>>()?;
    if crate::admin::import::duplicate_username(&usernames).is_some() {
        return Err(validation_error("批次内用户名重复"));
    }
    let mut parsed_whitelists = Vec::with_capacity(request.items.len());
    for item in &request.items {
        validate_remark(item.remark.as_deref())?;
        let parsed = parse_whitelist(&item.whitelist)?;
        let cidrs: Vec<String> = parsed.iter().map(ToString::to_string).collect();
        let ip_types: Vec<&str> = parsed.iter().map(|cidr| cidr.ip_type()).collect();
        parsed_whitelists.push((cidrs, ip_types));
    }
    let found: Vec<(UserId, String)> =
        sqlx::query_as("SELECT id,username FROM user_account WHERE username=ANY($1)")
            .bind(&usernames)
            .fetch_all(&pool)
            .await
            .map_err(AppError::internal)?;
    let ids: HashMap<String, UserId> = found.into_iter().map(|(id, name)| (name, id)).collect();
    let target_ids = usernames
        .iter()
        .map(|username| {
            ids.get(username)
                .copied()
                .ok_or_else(|| AppError::biz(ErrorCode::UserNotFound, "导入用户不存在"))
        })
        .collect::<AppResult<Vec<_>>>()?;
    let imported_count = target_ids.len();
    let mut ipv4_modes = Vec::with_capacity(request.items.len());
    let mut ipv6_modes = Vec::with_capacity(request.items.len());
    let mut ip_scopes = Vec::with_capacity(request.items.len());
    let mut enabled = Vec::with_capacity(request.items.len());
    let mut remarks = Vec::with_capacity(request.items.len());
    let mut expiries = Vec::with_capacity(request.items.len());
    for item in &request.items {
        ipv4_modes.push(item.ipv4_mode.as_db_str());
        ipv6_modes.push(item.ipv6_mode.as_db_str());
        ip_scopes.push(item.ip_scope.as_db_str());
        enabled.push(item.is_enabled);
        remarks.push(item.remark.clone());
        expiries.push(item.expire_at);
    }
    let actor_id = actor.user_id;
    let ip = client_ip.map(|value| value.to_string());
    in_transaction(&pool,move|tx|Box::pin(async move{
        let locked: Vec<UserId> = sqlx::query_scalar("SELECT id FROM user_account WHERE id=ANY($1) ORDER BY id FOR UPDATE")
            .bind(&target_ids).fetch_all(&mut **tx).await.map_err(AppError::internal)?;
        if locked.len() != target_ids.len() { return Err(AppError::biz(ErrorCode::UserNotFound,"导入用户不存在")); }
        tx_check::require(tx, &actor, rhenium_auth::perm::WHITELIST_MANAGE).await?;
        sqlx::query("INSERT INTO user_ip_strategy(user_id,ipv4_mode,ipv6_mode,ip_scope,is_enabled,remark,created_by,expire_at) SELECT user_id,ipv4_mode,ipv6_mode,ip_scope,is_enabled,remark,$7,expire_at FROM UNNEST($1::bigint[],$2::text[],$3::text[],$4::text[],$5::boolean[],$6::text[],$8::timestamptz[]) AS input(user_id,ipv4_mode,ipv6_mode,ip_scope,is_enabled,remark,expire_at) ON CONFLICT(user_id) DO UPDATE SET ipv4_mode=EXCLUDED.ipv4_mode,ipv6_mode=EXCLUDED.ipv6_mode,ip_scope=EXCLUDED.ip_scope,is_enabled=EXCLUDED.is_enabled,remark=EXCLUDED.remark,created_by=EXCLUDED.created_by,expire_at=EXCLUDED.expire_at")
            .bind(&target_ids).bind(&ipv4_modes).bind(&ipv6_modes).bind(&ip_scopes).bind(&enabled).bind(&remarks).bind(actor_id).bind(&expiries).execute(&mut **tx).await.map_err(AppError::internal)?;
        let current: Vec<(UserId, Vec<String>)> = sqlx::query_as(
            "SELECT user_id, array_agg(ip_cidr::text ORDER BY id)
             FROM user_ip_whitelist WHERE user_id=ANY($1) GROUP BY user_id",
        ).bind(&target_ids).fetch_all(&mut **tx).await.map_err(AppError::internal)?;
        let mut current: HashMap<_, _> = current.into_iter().collect();
        let mut changed_users = Vec::new();
        let mut whitelist_user_ids = Vec::new();
        let mut whitelist_cidrs = Vec::new();
        let mut whitelist_types = Vec::new();
        for (user_id, (cidrs, types)) in target_ids.iter().zip(parsed_whitelists) {
            if current.remove(user_id).unwrap_or_default() == cidrs {
                continue;
            }
            changed_users.push(*user_id);
            for (cidr, ip_type) in cidrs.into_iter().zip(types) {
                whitelist_user_ids.push(*user_id);
                whitelist_cidrs.push(cidr);
                whitelist_types.push(ip_type);
            }
        }
        sqlx::query("DELETE FROM user_ip_whitelist WHERE user_id=ANY($1)")
            .bind(&changed_users).execute(&mut **tx).await.map_err(AppError::internal)?;
        sqlx::query("INSERT INTO user_ip_whitelist(user_id,ip_cidr,ip_type) SELECT * FROM UNNEST($1::bigint[],$2::text[],$3::text[])")
            .bind(&whitelist_user_ids).bind(&whitelist_cidrs).bind(&whitelist_types).execute(&mut **tx).await.map_err(AppError::internal)?;
        record_operation_log(tx,OperationLog{user_id:actor_id,op_type:"IMPORT",target_type:Some("user_ip_strategy"),target_id:None,summary:Some("批量导入用户 IP 策略"),detail:None,ip_address:ip.as_deref(),is_success:true}).await
    })).await?;
    Ok(dto::BatchIpStrategyImportResponse { imported_count })
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
