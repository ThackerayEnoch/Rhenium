use super::dto::{IpStrategyListItemDto, IpStrategyListQuery, IpStrategyStatus};
use crate::ip_policy::{IpMode, IpScope};
use crate::shared::escape_like_pattern;
use rhenium_core::{
    normalize_search_keyword, AppError, AppResult, PageData, PageQuery, UserId, UtcDateTime,
};
use rhenium_infra::db::PgPool;

#[derive(sqlx::FromRow)]
struct StrategyPageRow {
    total: i64,
    user_id: Option<UserId>,
    username: String,
    nickname: String,
    ipv4_mode: String,
    ipv6_mode: String,
    ip_scope: String,
    is_enabled: bool,
    status: String,
    remark: Option<String>,
    expire_at: Option<UtcDateTime>,
    updated_at: Option<UtcDateTime>,
    ipv4_cidr_count: i64,
    ipv6_cidr_count: i64,
}

pub(super) async fn list(
    pool: &PgPool,
    query: IpStrategyListQuery,
) -> AppResult<PageData<IpStrategyListItemDto>> {
    let defaults = PageQuery::default();
    let page = PageQuery {
        page: query.page.unwrap_or(defaults.page),
        page_size: query.page_size.unwrap_or(defaults.page_size),
    }
    .validate()?;
    let keyword = normalize_search_keyword(query.keyword.as_deref())?
        .map(|keyword| format!("{}%", escape_like_pattern(&keyword)));
    let status = query.status.map(|status| match status {
        IpStrategyStatus::Enabled => "enabled",
        IpStrategyStatus::Disabled => "disabled",
        IpStrategyStatus::Expired => "expired",
    });
    let rows: Vec<StrategyPageRow> = sqlx::query_as(
        "WITH classified AS (
            SELECT s.user_id, u.username, u.nickname, s.ipv4_mode, s.ipv6_mode, s.ip_scope,
                   s.is_enabled, s.remark, s.expire_at, s.updated_at,
                   CASE WHEN NOT s.is_enabled THEN 'disabled'
                        WHEN s.expire_at <= statement_timestamp() THEN 'expired'
                        ELSE 'enabled' END AS status
            FROM user_ip_strategy s JOIN user_account u ON u.id = s.user_id
            WHERE $1::text IS NULL OR u.username ILIKE $1 OR u.nickname ILIKE $1
         ), filtered AS (
            SELECT * FROM classified WHERE $2::text IS NULL OR status = $2
         ), paged AS (
            SELECT * FROM filtered ORDER BY user_id LIMIT $3 OFFSET $4
         ), counts AS (
            SELECT w.user_id, count(*) FILTER (WHERE w.ip_type = 'IPv4') AS v4,
                   count(*) FILTER (WHERE w.ip_type = 'IPv6') AS v6
            FROM user_ip_whitelist w JOIN paged p ON p.user_id = w.user_id GROUP BY w.user_id
         )
         SELECT totals.total, p.user_id, COALESCE(p.username, '') AS username,
                COALESCE(p.nickname, '') AS nickname, COALESCE(p.ipv4_mode, '') AS ipv4_mode,
                COALESCE(p.ipv6_mode, '') AS ipv6_mode, COALESCE(p.ip_scope, '') AS ip_scope,
                COALESCE(p.is_enabled, FALSE) AS is_enabled, COALESCE(p.status, '') AS status,
                p.remark, p.expire_at, p.updated_at,
                COALESCE(counts.v4, 0) AS ipv4_cidr_count, COALESCE(counts.v6, 0) AS ipv6_cidr_count
         FROM (SELECT count(*) AS total FROM filtered) totals
         LEFT JOIN paged p ON TRUE LEFT JOIN counts ON counts.user_id = p.user_id
         ORDER BY p.user_id",
    )
    .bind(keyword)
    .bind(status)
    .bind(page.limit)
    .bind(page.offset)
    .fetch_all(pool)
    .await
    .map_err(AppError::internal)?;
    let total = rows.first().map_or(0, |row| row.total);
    let items = rows
        .into_iter()
        .filter_map(|row| {
            let user_id = row.user_id?;
            Some(row.into_item(user_id))
        })
        .collect::<AppResult<_>>()?;
    Ok(PageData::new(items, total, page.page, page.page_size))
}

impl StrategyPageRow {
    fn into_item(self, user_id: UserId) -> AppResult<IpStrategyListItemDto> {
        let status = match self.status.as_str() {
            "enabled" => IpStrategyStatus::Enabled,
            "disabled" => IpStrategyStatus::Disabled,
            "expired" => IpStrategyStatus::Expired,
            _ => return Err(AppError::internal("Unexpected IP strategy status")),
        };
        Ok(IpStrategyListItemDto {
            user_id,
            username: self.username,
            nickname: self.nickname,
            ipv4_mode: IpMode::from_db_str(&self.ipv4_mode)?,
            ipv6_mode: IpMode::from_db_str(&self.ipv6_mode)?,
            ip_scope: IpScope::from_db_str(&self.ip_scope)?,
            is_enabled: self.is_enabled,
            status,
            remark: self.remark,
            expire_at: self.expire_at,
            updated_at: self
                .updated_at
                .ok_or_else(|| AppError::internal("Missing IP strategy version"))?,
            ipv4_cidr_count: self.ipv4_cidr_count,
            ipv6_cidr_count: self.ipv6_cidr_count,
        })
    }
}
