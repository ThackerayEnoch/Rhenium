use rhenium_auth::authz::{tx_check, AuthzContext};
use rhenium_auth::{perm, AuthSession, PolicyGuard};
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, ProblemId, RequestContext, UserId};
use rhenium_infra::{
    authz_read::AuthzResource,
    cache::{Block1CacheFamily, CacheClient, RedisKey},
    db::{
        bump_cache_epoch, bump_cache_epochs_batch, is_unique_violation, load_cache_epochs, PgPool,
    },
};
use sqlx::{Postgres, Transaction};

use super::{
    catalog,
    dto::{ProblemListItemDto, ProblemWrite},
};

pub(super) async fn cached_view(
    actor: Option<&AuthSession>,
    id: ProblemId,
) -> AppResult<Option<bool>> {
    AuthzContext::resource(
        actor,
        "problem:view",
        AuthzResource::Problem(id),
        move |conn, actor, _, _| {
            Box::pin(async move {
                let visibility: i16 =
                    sqlx::query_scalar("SELECT visibility FROM problem WHERE id = $1")
                        .bind(id)
                        .fetch_optional(conn)
                        .await
                        .map_err(AppError::internal)?
                        .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
                let can_see_all = PolicyGuard::has_permission(actor, perm::PROBLEM_VIEW_ALL);
                if visibility != 1 && !can_see_all {
                    return Err(AppError::biz(ErrorCode::ProblemHidden, "题目不可见"));
                }
                Ok(can_see_all)
            })
        },
    )
    .await
}

pub(crate) async fn cached_owner(
    actor: &AuthSession,
    id: ProblemId,
    testcase: bool,
) -> AppResult<Option<()>> {
    let (policy, permission) = if testcase {
        (
            "problem:owner_manage:testcase",
            perm::PROBLEM_TESTCASE_MANAGE_ALL,
        )
    } else {
        ("problem:owner_manage:update", perm::PROBLEM_UPDATE_ALL)
    };
    AuthzContext::resource(
        Some(actor),
        policy,
        AuthzResource::Problem(id),
        move |conn, actor, _, _| {
            Box::pin(async move {
                let owner = sqlx::query_scalar("SELECT created_by FROM problem WHERE id = $1")
                    .bind(id)
                    .fetch_optional(conn)
                    .await
                    .map_err(AppError::internal)?
                    .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
                PolicyGuard::require_owner_or_permission(actor, owner, permission)
            })
        },
    )
    .await
}

pub fn validate_problem(input: &ProblemWrite) -> AppResult<ProblemWrite> {
    use crate::shared::validation_error;

    let title = input.title.trim();
    if !(1..=128).contains(&title.chars().count()) || title.contains('\0') {
        return Err(validation_error(
            "题目标题不能为空，不能包含非法字符，且不超过 128 个字符",
        ));
    }
    let display_id = input
        .display_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if display_id.is_some_and(|value| {
        value.len() > 32
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    }) {
        return Err(validation_error(
            "展示编号仅支持字母、数字、下划线和连字符，且不超过 32 个字符",
        ));
    }
    if !matches!(input.visibility, 1 | 2) {
        return Err(validation_error("题目可见性必须为公开(1)或隐藏(2)"));
    }
    if !matches!(input.judge_mode.as_str(), "default" | "spj" | "interactive") {
        return Err(validation_error("判题模式无效"));
    }
    if !(100..=30_000).contains(&input.time_limit_ms) {
        return Err(validation_error("时间限制需在 100 至 30000 ms 之间"));
    }
    if !(16..=2_048).contains(&input.memory_limit_mb) {
        return Err(validation_error("内存限制需在 16 至 2048 MiB 之间"));
    }
    if !(16..=2_048).contains(&input.stack_limit_mb) {
        return Err(validation_error("栈限制需在 16 至 2048 MiB 之间"));
    }
    if input.examples.len() > 20
        || input.examples.iter().any(|example| {
            example.input.len() > 65_536
                || example.output.len() > 65_536
                || example.input.contains('\0')
                || example.output.contains('\0')
        })
    {
        return Err(validation_error(
            "样例数量不能超过 20 组，且单组输入输出各自不超过 64 KiB",
        ));
    }
    if !(1..=50).contains(&input.language_ids.len()) {
        return Err(validation_error("请至少选择 1 种且不超过 50 种编程语言"));
    }
    if input.tag_ids.len() > 20 {
        return Err(validation_error("标签数量不能超过 20 个"));
    }
    if [
        &input.description,
        &input.input_desc,
        &input.output_desc,
        &input.hint,
    ]
    .into_iter()
    .filter_map(|value| value.as_deref())
    .any(|value| value.contains('\0'))
    {
        return Err(validation_error("题面内容不能包含非法字符"));
    }
    if input
        .spj_code
        .as_deref()
        .is_some_and(|value| value.len() > 65_536 || value.contains('\0'))
    {
        return Err(validation_error(
            "判题程序代码不能超过 64 KiB 且不能包含非法字符",
        ));
    }
    if input
        .spj_language
        .as_deref()
        .is_some_and(|value| value.chars().count() > 16 || value.contains('\0'))
    {
        return Err(validation_error("判题程序语言长度不能超过 16 个字符"));
    }
    if input.judge_mode != "default"
        && (input
            .spj_code
            .as_deref()
            .is_none_or(|code| code.trim().is_empty())
            || input
                .spj_language
                .as_deref()
                .is_none_or(|language| language.trim().is_empty()))
    {
        return Err(validation_error("请填写判题程序代码并选择编译语言"));
    }
    let mut output = input.clone();
    if output.judge_mode == "default" {
        output.spj_code = None;
        output.spj_language = None;
    }
    output.title = title.to_owned();
    output.display_id = display_id.map(str::to_owned);
    output.language_ids.sort_unstable();
    output.language_ids.dedup();
    output.tag_ids.sort_unstable();
    output.tag_ids.dedup();
    Ok(output)
}

pub fn judge_configuration_changed(old: &ProblemWrite, new: &ProblemWrite) -> bool {
    old.judge_mode != new.judge_mode
        || old.judge_case_mode != new.judge_case_mode
        || old.spj_code != new.spj_code
        || old.spj_language != new.spj_language
        || old.time_limit_ms != new.time_limit_ms
        || old.memory_limit_mb != new.memory_limit_mb
        || old.stack_limit_mb != new.stack_limit_mb
        || old.remove_end_blank != new.remove_end_blank
        || {
            let mut old_ids = old.language_ids.clone();
            old_ids.sort_unstable();
            old_ids.dedup();
            let mut new_ids = new.language_ids.clone();
            new_ids.sort_unstable();
            new_ids.dedup();
            old_ids != new_ids
        }
}

async fn validate_references(
    tx: &mut Transaction<'_, Postgres>,
    request: &ProblemWrite,
) -> AppResult<()> {
    let languages_valid: bool = sqlx::query_scalar(
        "SELECT COUNT(*) = cardinality($1::bigint[]) FROM
         (SELECT id FROM language WHERE id = ANY($1) AND is_enabled = TRUE FOR SHARE) AS matched",
    )
    .bind(&request.language_ids)
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::internal)?;
    if !languages_valid {
        return Err(AppError::biz(
            ErrorCode::SubmissionLanguageUnsupported,
            "题目包含未启用的编程语言",
        ));
    }
    let tags_valid: bool = sqlx::query_scalar(
        "SELECT COUNT(*) = cardinality($1::bigint[]) FROM
         (SELECT id FROM tag WHERE id = ANY($1) FOR SHARE) AS matched",
    )
    .bind(&request.tag_ids)
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::internal)?;
    if !tags_valid {
        return Err(crate::shared::validation_error("包含不存在的标签"));
    }
    Ok(())
}

async fn check_spj_language(
    tx: &mut Transaction<'_, Postgres>,
    mode: &str,
    language: Option<&str>,
) -> AppResult<()> {
    if mode == "default" {
        return Ok(());
    }
    let found: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM language WHERE name=$1 AND is_enabled=TRUE AND is_spj=TRUE)",
    )
    .bind(language)
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::internal)?;
    if found {
        Ok(())
    } else {
        Err(crate::shared::validation_error(
            "所选判题程序语言未启用或不支持特判",
        ))
    }
}

pub(super) async fn create(
    pool: &PgPool,
    actor: &AuthSession,
    context: &RequestContext,
    request: ProblemWrite,
) -> AppResult<ProblemListItemDto> {
    let request = validate_problem(&request)?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let actor = tx_check::actor(&mut tx, actor).await?;
    PolicyGuard::require_permission(&actor, perm::PROBLEM_CREATE)?;
    validate_references(&mut tx, &request).await?;
    check_spj_language(
        &mut tx,
        &request.judge_mode,
        request.spj_language.as_deref(),
    )
    .await?;
    bump_cache_epoch(&mut tx, "problem_create", 0).await?;
    let examples = serde_json::to_value(&request.examples).map_err(AppError::internal)?;
    let id = sqlx::query_scalar::<_, ProblemId>("INSERT INTO problem (display_id,title,description,input_desc,output_desc,examples,hint,visibility,judge_mode,spj_code,spj_language,time_limit_ms,memory_limit_mb,stack_limit_mb,remove_end_blank,code_share,open_case_result,created_by,updated_by,judge_case_mode) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$18,$19) RETURNING id")
        .bind(&request.display_id).bind(&request.title).bind(&request.description).bind(&request.input_desc).bind(&request.output_desc).bind(examples).bind(&request.hint).bind(request.visibility).bind(&request.judge_mode).bind(&request.spj_code).bind(&request.spj_language).bind(request.time_limit_ms).bind(request.memory_limit_mb).bind(request.stack_limit_mb).bind(request.remove_end_blank).bind(request.code_share).bind(request.open_case_result).bind(actor.user_id).bind(request.judge_case_mode.as_str())
        .fetch_one(&mut *tx).await.map_err(problem_write_error)?;
    sqlx::query("INSERT INTO problem_statistics (problem_id) VALUES ($1)")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    insert_links(&mut tx, id, &request).await?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "CREATE",
        "problem",
        Some(id.get()),
        "创建题目",
        None,
        context,
    )
    .await?;
    let item = catalog::list_item(&mut tx, id, Some(actor.user_id)).await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(item)
}

pub(super) async fn update(
    pool: &PgPool,
    cache: &CacheClient,
    id: ProblemId,
    actor: &AuthSession,
    context: &RequestContext,
    request: ProblemWrite,
) -> AppResult<ProblemListItemDto> {
    cached_owner(actor, id, false).await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (owner, old_visibility, old_title): (UserId, i16, String) =
        sqlx::query_as("SELECT created_by, visibility, title FROM problem WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    let actor = tx_check::actor(&mut tx, actor).await?;
    PolicyGuard::require_permission_prefix(&actor, perm::PROBLEM_UPDATE)?;
    PolicyGuard::require_owner_or_permission(&actor, owner, perm::PROBLEM_UPDATE_ALL)?;
    let request = validate_problem(&request)?;
    validate_references(&mut tx, &request).await?;
    check_spj_language(
        &mut tx,
        &request.judge_mode,
        request.spj_language.as_deref(),
    )
    .await?;
    let contest_ids: Vec<ContestId> = sqlx::query_scalar(
        "SELECT contest_id FROM contest_problem WHERE problem_id=$1 ORDER BY contest_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    let epoch_ids: Vec<_> = contest_ids.iter().map(|cid| cid.get()).collect();
    bump_cache_epochs_batch(&mut tx, "contest_problem_proj", &epoch_ids).await?;
    let mut old_ranks = Vec::new();
    if request.title != old_title && !contest_ids.is_empty() {
        let changed = bump_cache_epochs_batch(&mut tx, "contest_rank", &epoch_ids).await?;
        let sysadmins = load_cache_epochs(&mut *tx, &[("sysadmin_members", 0)]).await?[0];
        for (cid, rank) in changed {
            let id = ContestId::try_from(cid).map_err(AppError::internal)?;
            let tag = format!(
                "{}_{cid}_e{}_{sysadmins}",
                Block1CacheFamily::ContestRank.tag_prefix(),
                rank - 1
            );
            old_ranks.push((id, tag));
        }
    }
    if old_visibility != 1 && request.visibility == 1 {
        let active: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM contest_problem cp JOIN contest c ON c.id=cp.contest_id WHERE cp.problem_id=$1 AND c.is_visible=TRUE AND c.end_time>NOW())").bind(id).fetch_one(&mut *tx).await.map_err(AppError::internal)?;
        if active {
            return Err(AppError::biz(
                ErrorCode::ProblemLockedByActiveContest,
                "题目关联进行中的比赛，暂不能公开",
            ));
        }
    }
    let examples = serde_json::to_value(&request.examples).map_err(AppError::internal)?;
    sqlx::query("UPDATE problem SET display_id=$1,title=$2,description=$3,input_desc=$4,output_desc=$5,examples=$6,hint=$7,visibility=$8,judge_mode=$9,spj_code=$10,spj_language=$11,time_limit_ms=$12,memory_limit_mb=$13,stack_limit_mb=$14,remove_end_blank=$15,code_share=$16,open_case_result=$17,updated_by=$18,judge_case_mode=$21,judge_version=judge_version+CASE WHEN judge_case_mode IS DISTINCT FROM $21 OR judge_mode IS DISTINCT FROM $9 OR spj_code IS DISTINCT FROM $10 OR spj_language IS DISTINCT FROM $11 OR time_limit_ms IS DISTINCT FROM $12 OR memory_limit_mb IS DISTINCT FROM $13 OR stack_limit_mb IS DISTINCT FROM $14 OR remove_end_blank IS DISTINCT FROM $15 OR EXISTS (SELECT language_id FROM problem_language WHERE problem_id=$19 EXCEPT SELECT unnest($20::bigint[])) OR EXISTS (SELECT unnest($20::bigint[]) EXCEPT SELECT language_id FROM problem_language WHERE problem_id=$19) THEN 1 ELSE 0 END WHERE id=$19")
        .bind(&request.display_id).bind(&request.title).bind(&request.description).bind(&request.input_desc).bind(&request.output_desc).bind(examples).bind(&request.hint).bind(request.visibility).bind(&request.judge_mode).bind(&request.spj_code).bind(&request.spj_language).bind(request.time_limit_ms).bind(request.memory_limit_mb).bind(request.stack_limit_mb).bind(request.remove_end_blank).bind(request.code_share).bind(request.open_case_result).bind(actor.user_id).bind(id).bind(&request.language_ids).bind(request.judge_case_mode.as_str()).execute(&mut *tx).await.map_err(problem_write_error)?;
    sqlx::query("DELETE FROM problem_language WHERE problem_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    sqlx::query("DELETE FROM problem_tag WHERE problem_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    insert_links(&mut tx, id, &request).await?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "UPDATE",
        "problem",
        Some(id.get()),
        "更新题目",
        None,
        context,
    )
    .await?;
    let item = catalog::list_item(&mut tx, id, Some(actor.user_id)).await?;
    bump_cache_epoch(&mut tx, "problem_display", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    let mut keys = old_ranks
        .iter()
        .flat_map(|(cid, tag)| [RedisKey::ContestRank(*cid), RedisKey::CacheV2Data(tag)])
        .collect::<Vec<_>>();
    keys.extend(
        contest_ids
            .into_iter()
            .map(|cid| RedisKey::ContestProblemLimits { cid, pid: id }),
    );
    cache.invalidate_many(&keys).await;
    Ok(item)
}

async fn insert_links(
    tx: &mut Transaction<'_, Postgres>,
    id: ProblemId,
    request: &ProblemWrite,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO problem_language (problem_id,language_id) SELECT $1, unnest($2::bigint[])",
    )
    .bind(id)
    .bind(&request.language_ids)
    .execute(&mut **tx)
    .await
    .map_err(AppError::internal)?;
    sqlx::query("INSERT INTO problem_tag (problem_id,tag_id) SELECT $1, unnest($2::bigint[])")
        .bind(id)
        .bind(&request.tag_ids)
        .execute(&mut **tx)
        .await
        .map_err(AppError::internal)?;
    Ok(())
}

fn problem_write_error(error: sqlx::Error) -> AppError {
    if is_unique_violation(&error, Some("uk_problem_display_id")) {
        AppError::biz(ErrorCode::ProblemAlreadyExists, "题目编号已存在")
    } else {
        AppError::internal(error)
    }
}
