use std::collections::HashSet;

use rhenium_core::{AppError, AppResult, ErrorCode, ProblemId, UserId};
use sqlx::PgConnection;

use super::dto::{ContestLineupEntry, SaveContestRequest};
use crate::shared::{validate_text, validation_error, ContestAccessMode};

pub fn validate_contest(
    request: &SaveContestRequest,
    preserve_password: bool,
) -> AppResult<ContestAccessMode> {
    validate_text(&request.title, 128, true)?;
    if request.start_time >= request.end_time {
        return Err(validation_error("竞赛结束时间必须晚于开始时间"));
    }
    if request
        .description
        .as_ref()
        .is_some_and(|value| value.len() > 100_000 || value.contains('\0'))
    {
        return Err(validation_error("竞赛描述过长或含无效字符"));
    }
    if request
        .password
        .as_ref()
        .is_some_and(|value| value.contains('\0'))
    {
        return Err(validation_error("竞赛口令含无效字符"));
    }
    let access_mode = match request.access_mode.as_str() {
        "public" => ContestAccessMode::Public,
        "protected" => ContestAccessMode::Protected,
        "private" => ContestAccessMode::Private,
        _ => return Err(validation_error("竞赛准入模式无效")),
    };
    if access_mode == ContestAccessMode::Protected {
        match request.password.as_deref() {
            Some(password) => {
                validate_text(password, 64, true)?;
                if password.chars().any(char::is_control) {
                    return Err(validation_error("竞赛口令含控制字符"));
                }
            }
            None if preserve_password => {}
            None => return Err(validation_error("保护赛必须设置口令")),
        }
    }
    language_ids(request)?;
    validate_lineup(&request.problems)?;
    Ok(access_mode)
}

fn language_ids(request: &SaveContestRequest) -> AppResult<Vec<i64>> {
    let mut ids = request.language_ids.clone();
    ids.sort_unstable();
    ids.dedup();
    if !(1..=50).contains(&ids.len()) {
        return Err(unsupported_language());
    }
    Ok(ids)
}

fn unsupported_language() -> AppError {
    AppError::biz(
        ErrorCode::SubmissionLanguageUnsupported,
        "竞赛语言不存在、未启用或数量无效",
    )
}

pub fn validate_lineup(problems: &[ContestLineupEntry]) -> AppResult<()> {
    if !(1..=52).contains(&problems.len()) {
        return Err(validation_error("竞赛题目数量必须在 1 至 52 之间"));
    }
    let mut ids = HashSet::new();
    let mut sequences = HashSet::new();
    for problem in problems {
        if !ids.insert(problem.problem_id)
            || !sequences.insert(problem.display_seq)
            || !(0..problems.len() as i32).contains(&problem.display_seq)
        {
            return Err(validation_error("题目不能重复，序号必须从 0 连续排列"));
        }
        if problem
            .time_limit_ms
            .is_some_and(|limit| !(100..=30_000).contains(&limit))
            || [problem.memory_limit_mb, problem.stack_limit_mb]
                .into_iter()
                .flatten()
                .any(|limit| !(16..=2_048).contains(&limit))
        {
            return Err(validation_error("赛内题目限制超出范围"));
        }
    }
    Ok(())
}

pub fn validate_language_intersection(
    problems: &[ProblemId],
    matching: &HashSet<ProblemId>,
) -> AppResult<()> {
    if problems.iter().any(|id| !matching.contains(id)) {
        return Err(validation_error(
            "所有竞赛题目必须存在并至少共享一种启用语言",
        ));
    }
    Ok(())
}

pub(super) async fn lock_references(
    conn: &mut PgConnection,
    request: &SaveContestRequest,
) -> AppResult<Vec<i64>> {
    let languages = language_ids(request)?;
    let found: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM language WHERE id = ANY($1) AND is_enabled ORDER BY id FOR SHARE",
    )
    .bind(&languages)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    if found != languages {
        return Err(unsupported_language());
    }
    let problems: Vec<ProblemId> = request
        .problems
        .iter()
        .map(|problem| problem.problem_id)
        .collect();
    let compatible = sqlx::query_scalar(
        "SELECT p.id FROM problem p JOIN problem_language pl ON p.id = pl.problem_id
         WHERE p.id = ANY($1) AND pl.language_id = ANY($2)
         ORDER BY p.id, pl.language_id FOR SHARE OF p, pl",
    )
    .bind(&problems)
    .bind(&languages)
    .fetch_all(conn)
    .await
    .map_err(AppError::internal)?;
    validate_language_intersection(&problems, &compatible.into_iter().collect())?;
    Ok(languages)
}

pub(super) async fn active_users(
    conn: &mut PgConnection,
    ids: &[UserId],
    min: usize,
    max: usize,
    excluded: Option<UserId>,
) -> AppResult<Vec<UserId>> {
    if !(min..=max).contains(&ids.len()) || excluded.is_some_and(|id| ids.contains(&id)) {
        return Err(validation_error("用户数量或协作者无效"));
    }
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let found: Vec<UserId> = sqlx::query_scalar(
        "SELECT id FROM user_account WHERE id = ANY($1) AND NOT is_disabled
           AND (expire_at IS NULL OR expire_at > NOW()) ORDER BY id FOR SHARE",
    )
    .bind(&ids)
    .fetch_all(conn)
    .await
    .map_err(AppError::internal)?;
    if found != ids {
        return Err(validation_error("用户不存在或已停用"));
    }
    Ok(ids)
}

pub(super) async fn existing_users(
    conn: &mut PgConnection,
    ids: &[UserId],
    min: usize,
    max: usize,
    excluded: Option<UserId>,
) -> AppResult<Vec<UserId>> {
    if !(min..=max).contains(&ids.len()) || excluded.is_some_and(|id| ids.contains(&id)) {
        return Err(validation_error("用户数量或协作者无效"));
    }
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let found: Vec<UserId> =
        sqlx::query_scalar("SELECT id FROM user_account WHERE id = ANY($1) ORDER BY id FOR SHARE")
            .bind(&ids)
            .fetch_all(&mut *conn)
            .await
            .map_err(AppError::internal)?;
    if found != ids {
        return Err(validation_error("用户不存在"));
    }
    Ok(ids)
}
