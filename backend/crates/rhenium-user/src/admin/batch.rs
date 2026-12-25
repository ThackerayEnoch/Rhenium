use super::{
    dto, import,
    service::{map_admin_user, AdminUserRow},
};
use crate::audit::{record_operation_log, OperationLog};
use crate::auth::{map_user_write_error, normalize_and_validate_username};
use crate::shared::{normalize_email, normalize_student_no, validate_nickname, RoleBadgeDto};
use rhenium_auth::{authz::tx_check, perm, role, AuthSession, PasswordPolicyConfig};
use rhenium_core::{AppError, AppResult, ErrorCode, RequestContext, UtcDateTime};
use rhenium_infra::db::{bump_cache_epoch, in_transaction, PgPool};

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
    if !(1..=500).contains(&request.items.len()) {
        return Err(crate::shared::validation_error("导入条数必须为 1 至 500"));
    }

    let passwords = import::BatchPasswords::validate(&request, fixed, policy)?;
    let restricted = passwords.restricted();
    let mut prepared = Vec::with_capacity(request.items.len());
    let mut usernames = Vec::with_capacity(request.items.len());
    let mut emails = std::collections::HashSet::new();
    let mut student_numbers = std::collections::HashSet::new();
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
        let email = item
            .email
            .as_deref()
            .map(normalize_email)
            .transpose()?
            .flatten();
        let student_no = item
            .student_no
            .as_deref()
            .map(normalize_student_no)
            .transpose()?
            .flatten();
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

    let existing: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_account WHERE username=ANY($1))")
            .bind(&usernames)
            .fetch_one(&pool)
            .await
            .map_err(AppError::internal)?;
    if existing {
        return Err(AppError::biz(ErrorCode::UserAlreadyExists, "用户名已存在"));
    }
    let mut password_hashes = Vec::with_capacity(prepared.len());
    for item in &mut prepared {
        password_hashes
            .push(rhenium_auth::hash_password(std::mem::take(&mut item.password)).await?);
    }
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
    let (rows, user_role_name) = in_transaction(&pool, move |transaction| Box::pin(async move {
        tx_check::require(transaction, &actor, perm::USER_CREATE).await?;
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
        let user_role_name: String = sqlx::query_scalar("SELECT name FROM role WHERE code=$1 AND is_enabled=TRUE")
            .bind(role::USER).fetch_one(&mut **transaction).await.map_err(AppError::internal)?;
        Ok((rows, user_role_name))
    })).await?;
    let items = rows
        .into_iter()
        .zip(generated_passwords)
        .map(|(row, generated_password)| {
            let user = map_admin_user(
                row,
                vec![RoleBadgeDto {
                    code: role::USER.to_owned(),
                    name: user_role_name.clone(),
                }],
                0,
                None,
            );
            dto::BatchImportedUserItemDto {
                user,
                generated_password,
            }
        })
        .collect::<Vec<_>>();
    let created_count = items.len();
    Ok(dto::BatchImportUsersResponse {
        created_count,
        items,
    })
}
