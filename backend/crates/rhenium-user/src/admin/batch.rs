use super::{
    dto, import,
    service::{load_admin_user_roles, map_admin_user, AdminUserRow},
};
use crate::audit::{record_operation_log, OperationLog};
use crate::auth::{map_user_write_error, normalize_and_validate_username};
use crate::shared::{normalize_email, normalize_student_no, validate_nickname, validation_error};
use rhenium_auth::{
    authz::tx_check, password::hash_password_with_failure_flag, perm, role, AuthSession,
    PasswordPolicyConfig, PolicyGuard,
};
use rhenium_core::{AppError, AppResult, ErrorCode, RequestContext, UtcDateTime};
use rhenium_infra::db::{bump_cache_epoch, in_transaction, PgPool};
use std::collections::HashSet;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, OnceLock,
};
use std::{future::Future, ops::AsyncFnOnce};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    task::JoinSet,
};

static BATCH_HASH_SEMAPHORE: OnceLock<Arc<Semaphore>> = OnceLock::new();

fn batch_hash_parallelism() -> usize {
    std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, 8)
}

pub(super) async fn check_import_users(
    pool: &PgPool,
    request: dto::BatchImportConflictCheckRequest,
) -> AppResult<dto::BatchImportConflictCheckResponse> {
    if !(1..=2000).contains(&request.items.len()) {
        return Err(validation_error("导入冲突检查条数必须为 1 至 2000"));
    }

    let mut usernames = HashSet::new();
    let mut emails = HashSet::new();
    let mut student_nos = HashSet::new();
    for item in request.items {
        usernames.insert(normalize_and_validate_username(&item.username)?);
        emails.extend(optional_identifier(item.email.as_deref(), normalize_email)?);
        student_nos.extend(optional_identifier(
            item.student_no.as_deref(),
            normalize_student_no,
        )?);
    }

    find_identifier_conflicts(
        pool,
        &usernames.into_iter().collect::<Vec<_>>(),
        &emails.into_iter().collect::<Vec<_>>(),
        &student_nos.into_iter().collect::<Vec<_>>(),
    )
    .await
}

fn optional_identifier(
    raw: Option<&str>,
    normalize: impl FnOnce(&str) -> AppResult<Option<String>>,
) -> AppResult<Option<String>> {
    Ok(raw.map(normalize).transpose()?.flatten())
}

async fn find_identifier_conflicts(
    pool: &PgPool,
    usernames: &[String],
    emails: &[String],
    student_nos: &[String],
) -> AppResult<dto::BatchImportConflictCheckResponse> {
    let (mut existing_usernames, mut existing_emails, mut existing_student_nos): (
        Vec<String>,
        Vec<String>,
        Vec<String>,
    ) = sqlx::query_as(
        "SELECT
            ARRAY(SELECT username FROM user_account WHERE username = ANY($1)),
            ARRAY(SELECT email FROM user_account WHERE email IS NOT NULL AND email = ANY($2)),
            ARRAY(SELECT student_no FROM user_account
                  WHERE student_no IS NOT NULL AND student_no = ANY($3))",
    )
    .bind(usernames)
    .bind(emails)
    .bind(student_nos)
    .fetch_one(pool)
    .await
    .map_err(AppError::internal)?;
    // Each column has a unique index. Sort independently of the database collation.
    existing_usernames.sort_unstable();
    existing_emails.sort_unstable();
    existing_student_nos.sort_unstable();
    Ok(dto::BatchImportConflictCheckResponse {
        existing_usernames,
        existing_emails,
        existing_student_nos,
    })
}

async fn hash_batch_passwords<F>(
    passwords: Vec<String>,
    semaphore: &Arc<Semaphore>,
    hash: impl Fn(String, OwnedSemaphorePermit, Arc<AtomicBool>) -> F,
) -> AppResult<Vec<String>>
where
    F: Future<Output = AppResult<String>> + Send + 'static,
{
    let mut hashes = vec![String::new(); passwords.len()];
    let mut jobs = JoinSet::new();
    let failed = Arc::new(AtomicBool::new(false));
    for (index, password) in passwords.into_iter().enumerate() {
        if failed.load(Ordering::Acquire) {
            break;
        }
        // Keep our place in the semaphore queue while processing completed jobs.
        let acquire = Arc::clone(semaphore).acquire_owned();
        tokio::pin!(acquire);
        let permit = loop {
            tokio::select! {
                biased;
                Some(result) = jobs.join_next() => {
                    let (row, hash) = result.map_err(AppError::internal)??;
                    hashes[row] = hash;
                }
                permit = &mut acquire => break permit.map_err(AppError::internal)?,
            }
        };
        // A worker can fail and return its permit while the lease is pending.
        if failed.load(Ordering::Acquire) {
            break;
        }
        let job = hash(password, permit, Arc::clone(&failed));
        jobs.spawn(async move { Ok::<_, AppError>((index, job.await?)) });
    }
    while let Some(result) = jobs.join_next().await {
        let (row, hash) = result.map_err(AppError::internal)??;
        hashes[row] = hash;
    }
    Ok(hashes)
}

struct PreparedImportUser {
    username: String,
    nickname: String,
    email: Option<String>,
    student_no: Option<String>,
    profile: serde_json::Value,
    password: String,
    generated_password: Option<String>,
    password_initialized: bool,
    expire_at: Option<UtcDateTime>,
}

pub(super) async fn import_users(
    pool: PgPool,
    policy: PasswordPolicyConfig,
    actor: AuthSession,
    context: RequestContext,
    request: dto::BatchImportUsersRequest,
    fixed: import::FixedInitialPassword,
) -> AppResult<dto::BatchImportUsersResponse> {
    import_users_with_hasher(pool, policy, actor, context, request, fixed, |passwords| {
        let semaphore =
            BATCH_HASH_SEMAPHORE.get_or_init(|| Arc::new(Semaphore::new(batch_hash_parallelism())));
        hash_batch_passwords(passwords, semaphore, hash_password_with_failure_flag)
    })
    .await
}

async fn import_users_with_hasher(
    pool: PgPool,
    policy: PasswordPolicyConfig,
    actor: AuthSession,
    context: RequestContext,
    request: dto::BatchImportUsersRequest,
    fixed: import::FixedInitialPassword,
    hash_passwords: impl AsyncFnOnce(Vec<String>) -> AppResult<Vec<String>>,
) -> AppResult<dto::BatchImportUsersResponse> {
    if !(1..=500).contains(&request.items.len()) {
        return Err(crate::shared::validation_error("导入条数必须为 1 至 500"));
    }

    let passwords = import::BatchPasswords::validate(&request, fixed, policy)?;
    let restricted = passwords.restricted();
    let mut prepared = Vec::with_capacity(request.items.len());
    let mut usernames = Vec::with_capacity(request.items.len());
    let mut emails = HashSet::new();
    let mut student_numbers = HashSet::new();
    for item in request.items {
        let username = normalize_and_validate_username(&item.username)?;
        let nickname = item
            .nickname
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(validate_nickname)
            .transpose()?
            .unwrap_or_else(|| username.clone());
        let email = optional_identifier(item.email.as_deref(), normalize_email)?;
        let student_no = optional_identifier(item.student_no.as_deref(), normalize_student_no)?;
        if email
            .as_ref()
            .is_some_and(|value| !emails.insert(value.clone()))
            || student_no
                .as_ref()
                .is_some_and(|value| !student_numbers.insert(value.clone()))
        {
            return Err(AppError::biz(
                ErrorCode::UserAlreadyExists,
                "批次内邮箱或学号重复",
            ));
        }
        let mut profile = serde_json::json!({});
        if let Some(fields) = item.profile {
            fields.merge_into(&mut profile)?;
        }
        let (password, generated_password) = passwords.for_row(item.password, policy)?;
        let need_change_password = item
            .need_change_password
            .or(request.need_change_password)
            .unwrap_or(true);
        prepared.push(PreparedImportUser {
            username: username.clone(),
            nickname,
            email,
            student_no,
            profile,
            password,
            generated_password,
            password_initialized: !need_change_password,
            expire_at: item.expire_at.or(request.default_expire_at),
        });
        usernames.push(username);
    }
    if let Some(duplicate) = import::duplicate_username(&usernames) {
        return Err(AppError::biz(
            ErrorCode::UserAlreadyExists,
            format!("批次内用户名重复: {duplicate}"),
        ));
    }

    let existing = find_identifier_conflicts(
        &pool,
        &usernames,
        &emails.into_iter().collect::<Vec<_>>(),
        &student_numbers.into_iter().collect::<Vec<_>>(),
    )
    .await?;
    if !existing.existing_usernames.is_empty()
        || !existing.existing_emails.is_empty()
        || !existing.existing_student_nos.is_empty()
    {
        return Err(AppError::biz(
            ErrorCode::UserAlreadyExists,
            "用户名、邮箱或学号已存在",
        ));
    }
    let password_hashes = hash_passwords(
        prepared
            .iter_mut()
            .map(|item| std::mem::take(&mut item.password))
            .collect(),
    )
    .await?;
    let creator = actor.user_id;
    let ip = context.client_ip.map(|value| value.to_string());
    let generated_passwords = prepared
        .iter()
        .map(|item| item.generated_password.clone())
        .collect::<Vec<_>>();
    let usernames = prepared
        .iter()
        .map(|item| item.username.clone())
        .collect::<Vec<_>>();
    let nicknames = prepared
        .iter()
        .map(|item| item.nickname.clone())
        .collect::<Vec<_>>();
    let emails = prepared
        .iter()
        .map(|item| item.email.clone())
        .collect::<Vec<_>>();
    let student_numbers = prepared
        .iter()
        .map(|item| item.student_no.clone())
        .collect::<Vec<_>>();
    let profiles = prepared
        .iter()
        .map(|item| item.profile.clone())
        .collect::<Vec<_>>();
    let initialized = prepared
        .iter()
        .map(|item| item.password_initialized)
        .collect::<Vec<_>>();
    let expiries = prepared
        .iter()
        .map(|item| item.expire_at)
        .collect::<Vec<_>>();
    let items = in_transaction(&pool, move |transaction| Box::pin(async move {
        let actor = tx_check::actor(transaction, &actor).await?;
        PolicyGuard::require_permission(&actor, perm::USER_CREATE)?;
        let rows: Vec<AdminUserRow> = sqlx::query_as("WITH input AS (SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[], $5::jsonb[], $6::boolean[], $7::timestamptz[], $8::text[]) WITH ORDINALITY AS i(username,nickname,email,student_no,profile,password_initialized,expire_at,password_hash,ordinal)), inserted AS (INSERT INTO user_account(username,password_hash,nickname,email,student_no,profile,password_initialized,expire_at,must_change_initial_password) SELECT username,password_hash,nickname,email,student_no,profile,password_initialized,expire_at,$9 FROM input ORDER BY ordinal RETURNING id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at) SELECT inserted.* FROM inserted JOIN input USING(username) ORDER BY input.ordinal")
            .bind(&usernames).bind(&nicknames).bind(&emails).bind(&student_numbers).bind(&profiles).bind(&initialized).bind(&expiries).bind(&password_hashes).bind(restricted)
            .fetch_all(&mut **transaction).await.map_err(map_user_write_error)?;
        sqlx::query("INSERT INTO user_statistics(user_id) SELECT id FROM user_account WHERE username=ANY($1)")
            .bind(&usernames).execute(&mut **transaction).await.map_err(AppError::internal)?;
        let assigned = sqlx::query("INSERT INTO user_role(user_id,role_id) SELECT ua.id,r.id FROM user_account ua CROSS JOIN role r WHERE ua.username=ANY($1) AND r.code=$2 AND r.is_enabled=TRUE")
            .bind(&usernames).bind(role::USER).execute(&mut **transaction).await.map_err(AppError::internal)?;
        if assigned.rows_affected() != rows.len() as u64 { return Err(AppError::internal("default user role is missing or disabled")); }
        let names = rows.iter().map(|row| row.username.as_str()).collect::<Vec<_>>().join(",");
        let detail = serde_json::json!({"created_count": rows.len(), "usernames": names});
        record_operation_log(transaction, OperationLog { user_id: creator, op_type: "IMPORT", target_type: Some("user"), target_id: None, summary: Some("批量导入用户"), detail: Some(&detail), ip_address: ip.as_deref(), is_success: true }).await?;
        bump_cache_epoch(transaction, "user_create", 0).await?;
        let ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
        let mut roles = load_admin_user_roles(&mut **transaction, &ids).await?;
        Ok(rows
            .into_iter()
            .zip(generated_passwords)
            .map(|(row, generated_password)| {
                let user_roles = roles.remove(&row.id).unwrap_or_default();
                dto::BatchImportedUserItemDto {
                    user: map_admin_user(row, user_roles, &actor, None),
                    generated_password,
                }
            })
            .collect::<Vec<_>>())
    })).await?;
    let created_count = items.len();
    Ok(dto::BatchImportUsersResponse {
        created_count,
        items,
    })
}

#[cfg(test)]
#[path = "batch_tests.rs"]
mod tests;
