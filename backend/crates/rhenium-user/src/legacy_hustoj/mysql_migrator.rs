use super::{session_file::normalize_identity, unavailable};
use crate::auth::invalid_credentials;
use crate::shared::{normalize_email, validate_nickname};
use rhenium_core::{AppError, AppResult, ErrorCode, UserId, UtcDateTime};
use rhenium_infra::db::{bump_cache_epoch, is_unique_violation, PgPool};
use serde_json::json;
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};
use sqlx::types::time::PrimitiveDateTime;
use sqlx::{Acquire, Executor, MySqlPool, Postgres, Transaction};
use std::{future::Future, pin::Pin, time::Duration};

#[derive(sqlx::FromRow)]
pub struct LegacyUser {
    pub user_id: String,
    pub password: Option<String>,
    pub nick: Option<String>,
    pub email: Option<String>,
    pub reg_time: Option<PrimitiveDateTime>,
    pub school: Option<String>,
    pub defunct: Option<String>,
}

pub trait LegacyUserSource: Send + Sync {
    fn lookup<'a>(
        &'a self,
        identity: &'a str,
    ) -> Pin<Box<dyn Future<Output = AppResult<Option<LegacyUser>>> + Send + 'a>>;
}

pub struct MySqlLegacyUserSource(MySqlPool);

impl MySqlLegacyUserSource {
    pub fn connect_lazy(url: &str) -> AppResult<Self> {
        let invalid_url = || AppError::internal("invalid HUSTOJ_LEGACY_MYSQL_URL");
        let dsn = url.strip_prefix("mysql://").ok_or_else(invalid_url)?;
        if url.trim() != url || url.chars().any(char::is_control) {
            return Err(invalid_url());
        }

        // SQLx falls back to localhost when the URL has no host.
        let authority = dsn.split(['/', '?', '#']).next().unwrap_or_default();
        let host_and_port = authority.rsplit('@').next().unwrap_or_default();
        if host_and_port.is_empty() || host_and_port.starts_with(':') {
            return Err(invalid_url());
        }
        let options: MySqlConnectOptions = url.parse().map_err(|_| invalid_url())?;
        Ok(Self(
            MySqlPoolOptions::new()
                .max_connections(4)
                .acquire_timeout(Duration::from_secs(3))
                .connect_lazy_with(options),
        ))
    }
}

impl std::fmt::Debug for MySqlLegacyUserSource {
    fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt.write_str("MySqlLegacyUserSource([REDACTED])")
    }
}

impl LegacyUserSource for MySqlLegacyUserSource {
    fn lookup<'a>(
        &'a self,
        identity: &'a str,
    ) -> Pin<Box<dyn Future<Output = AppResult<Option<LegacyUser>>> + Send + 'a>> {
        Box::pin(async move {
            let query = sqlx::query_as::<_, LegacyUser>(
                "SELECT user_id, password, nick, email, reg_time, school, defunct FROM users WHERE user_id = ? LIMIT 1",
            )
            .bind(identity)
            .fetch_optional(&self.0);
            match tokio::time::timeout(Duration::from_secs(5), query).await {
                Ok(Ok(user)) => Ok(user),
                _ => {
                    tracing::warn!(
                        reason = "mysql_source_unavailable",
                        "Legacy account source unavailable"
                    );
                    Err(unavailable())
                }
            }
        })
    }
}

async fn bound_account(pool: &PgPool, identity: &str) -> AppResult<Option<UserId>> {
    let binding = sqlx::query_scalar::<_, Option<UserId>>(
        "SELECT a.id FROM legacy_hustoj_user_binding b
         LEFT JOIN user_account a ON a.id=b.user_id WHERE b.legacy_user_id=$1",
    )
    .bind(identity)
    .fetch_optional(pool)
    .await
    .map_err(AppError::internal)?;
    binding
        .map(|target| target.ok_or_else(|| rejected_account("dangling_legacy_binding")))
        .transpose()
}

pub(super) struct ResolvedAccount {
    pub id: UserId,
    pub explicitly_bound: bool,
}

async fn match_existing_local_account(pool: &PgPool, identity: &str) -> AppResult<Option<UserId>> {
    let id = sqlx::query_scalar("SELECT id FROM user_account WHERE username=$1")
        .bind(identity)
        .fetch_optional(pool)
        .await
        .map_err(AppError::internal)?;
    if let Some(id) = id {
        ensure_local_match(pool, id, identity).await?;
    }
    Ok(id)
}

pub(crate) async fn ensure_local_match<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: UserId,
    identity: &str,
) -> AppResult<()> {
    let (bound_elsewhere, sysadmin): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM legacy_hustoj_user_binding WHERE user_id=$1 AND legacy_user_id<>$2),
                EXISTS (SELECT 1 FROM user_role ur JOIN role r ON r.id=ur.role_id
                        WHERE ur.user_id=$1 AND r.code=$3)",
    )
    .bind(id)
    .bind(identity)
    .bind(rhenium_auth::role::SYSADMIN)
    .fetch_one(executor)
    .await
    .map_err(AppError::internal)?;
    if bound_elsewhere {
        tracing::warn!(
            reason = "local_account_bound_to_other_legacy_user",
            "Legacy HUSTOJ local account match was rejected"
        );
        return Err(local_account_conflict());
    }
    if sysadmin {
        tracing::warn!(
            reason = "unbound_sysadmin_username_conflict",
            "Legacy HUSTOJ local account match was rejected"
        );
        return Err(local_account_conflict());
    }
    Ok(())
}

async fn resolve_existing_account(
    pool: &PgPool,
    identity: &str,
) -> AppResult<Option<ResolvedAccount>> {
    if let Some(id) = bound_account(pool, identity).await? {
        return Ok(Some(ResolvedAccount {
            id,
            explicitly_bound: true,
        }));
    }
    Ok(match_existing_local_account(pool, identity)
        .await?
        .map(|id| ResolvedAccount {
            id,
            explicitly_bound: false,
        }))
}

pub(super) async fn resolve_account(
    pool: &PgPool,
    source: Option<&dyn LegacyUserSource>,
    identity: &str,
) -> AppResult<ResolvedAccount> {
    if let Some(account) = resolve_existing_account(pool, identity).await? {
        return Ok(account);
    }
    let user = source
        .ok_or_else(|| rejected_account("mysql_source_unconfigured"))?
        .lookup(identity)
        .await?
        .ok_or_else(|| rejected_account("mysql_user_not_found"))?;
    if normalize_identity(&user.user_id).as_deref() != Some(identity) {
        return Err(rejected_account("mysql_identity_mismatch"));
    }
    if user
        .defunct
        .as_deref()
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("Y"))
    {
        return Err(legacy_account_locked());
    }
    let expire_at: UtcDateTime = sqlx::query_scalar(
        "SELECT (COALESCE($1::timestamp, now() AT TIME ZONE 'UTC') + INTERVAL '4 years') AT TIME ZONE 'UTC'",
    )
    .bind(user.reg_time)
    .fetch_one(pool)
    .await
    .map_err(AppError::internal)?;
    if expire_at <= UtcDateTime::now() {
        return Err(legacy_account_locked());
    }

    let account = NewAccount::from_source(identity, user, expire_at)?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let id = match account.insert(&mut tx).await {
        Ok(id) => id,
        Err(error) if is_unique_violation(&error, Some("uk_user_account_username")) => {
            return recover_conflict(pool, tx, identity).await;
        }
        Err(error) => return Err(AppError::internal(error)),
    };
    let binding = sqlx::query(
        "INSERT INTO legacy_hustoj_user_binding (legacy_user_id,user_id,bound_source)
         VALUES ($1,$2,'mysql_on_demand')",
    )
    .bind(identity)
    .bind(id)
    .execute(&mut *tx)
    .await;
    if let Err(error) = binding {
        if is_unique_violation(&error, Some("legacy_hustoj_user_binding_pkey")) {
            return recover_conflict(pool, tx, identity).await;
        }
        return Err(AppError::internal(error));
    }
    sqlx::query("INSERT INTO user_statistics (user_id) VALUES ($1)")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let assigned = sqlx::query(
        "INSERT INTO user_role (user_id,role_id) SELECT $1,id FROM role WHERE code='user' AND is_enabled",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    if assigned.rows_affected() != 1 {
        return Err(AppError::internal(
            "default user role is missing or disabled",
        ));
    }
    bump_cache_epoch(&mut tx, "user_create", 0).await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ResolvedAccount {
        id,
        explicitly_bound: true,
    })
}

async fn recover_conflict(
    pool: &PgPool,
    tx: Transaction<'_, Postgres>,
    identity: &str,
) -> AppResult<ResolvedAccount> {
    tx.rollback().await.map_err(AppError::internal)?;
    resolve_existing_account(pool, identity)
        .await?
        .ok_or_else(local_account_conflict)
}

fn local_account_conflict() -> AppError {
    AppError::biz(
        ErrorCode::UserAlreadyExists,
        "该用户名已被本地账号占用，请联系管理员处理",
    )
}

fn legacy_account_locked() -> AppError {
    AppError::biz(ErrorCode::AuthAccountLocked, "旧系统账户已禁用或过期")
}

fn rejected_account(reason: &'static str) -> AppError {
    tracing::warn!(reason, "Legacy HUSTOJ account lookup was rejected");
    invalid_credentials()
}

struct NewAccount<'a> {
    username: &'a str,
    hash: String,
    nickname: String,
    email: Option<String>,
    student_no: Option<&'a str>,
    profile: serde_json::Value,
    expire_at: UtcDateTime,
}

impl<'a> NewAccount<'a> {
    fn from_source(username: &'a str, user: LegacyUser, expire_at: UtcDateTime) -> AppResult<Self> {
        let hash = user
            .password
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| rejected_account("mysql_empty_password"))?;
        let hash = if [
            "{argon2}", "$argon2", "{bcrypt}", "$2a$", "$2b$", "$2y$", "{md5}",
        ]
        .iter()
        .any(|prefix| hash.starts_with(prefix))
        {
            hash.to_owned()
        } else {
            format!("{{md5}}{hash}")
        };
        let nickname: String = user
            .nick
            .as_deref()
            .unwrap_or_default()
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(32)
            .collect();
        let nickname =
            validate_nickname(&nickname).unwrap_or_else(|_| username.chars().take(32).collect());
        let email = user
            .email
            .as_deref()
            .and_then(|value| normalize_email(value).ok().flatten());
        let school = user
            .school
            .as_deref()
            .unwrap_or_default()
            .trim()
            .replace('\0', "");
        Ok(Self {
            username,
            hash,
            nickname,
            email,
            student_no: (username.chars().count() <= 32).then_some(username),
            profile: json!({ "school": school }),
            expire_at,
        })
    }

    fn retry_unique_conflict(&mut self, error: &sqlx::Error) -> bool {
        if is_unique_violation(error, Some("uk_user_account_email")) {
            let Some(email) = self.email.take() else {
                return false;
            };
            self.profile["legacy_duplicate_email"] = json!(email);
            return true;
        }
        is_unique_violation(error, Some("uk_user_account_student_no"))
            && self.student_no.take().is_some()
    }

    async fn insert(mut self, tx: &mut Transaction<'_, Postgres>) -> Result<UserId, sqlx::Error> {
        loop {
            let mut savepoint = tx.begin().await?;
            let insert = sqlx::query_scalar(
                "INSERT INTO user_account
                 (username,password_hash,nickname,email,student_no,profile,expire_at,
                  password_initialized,must_change_initial_password,is_disabled)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,FALSE,FALSE,FALSE) RETURNING id",
            )
            .bind(self.username)
            .bind(&self.hash)
            .bind(&self.nickname)
            .bind(&self.email)
            .bind(self.student_no)
            .bind(&self.profile)
            .bind(self.expire_at)
            .fetch_one(&mut *savepoint)
            .await;
            match insert {
                Ok(id) => {
                    savepoint.commit().await?;
                    return Ok(id);
                }
                Err(error) => {
                    savepoint.rollback().await?;
                    if self.retry_unique_conflict(&error) {
                        continue;
                    }
                    return Err(error);
                }
            }
        }
    }
}
