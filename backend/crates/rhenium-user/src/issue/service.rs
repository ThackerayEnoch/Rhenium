use rhenium_auth::{perm, AuthSession, PolicyGuard};
use rhenium_core::{AppError, AppResult, ErrorCode, UserId};

use crate::shared::validation_error;

use super::dto::IssueEditRole;

#[path = "read.rs"]
mod read;
#[path = "write.rs"]
mod write;

pub(super) use read::{detail, list};
pub(super) use write::{comment, create, remove, remove_comment, update};

const CLOSED_STATUS: i16 = 4;
const MAX_DISTINCT_TAGS: usize = 10;
const MAX_REQUESTED_TAGS: usize = 100;

pub fn can_view_issue(actor: Option<&AuthSession>, author_id: UserId, is_visible: bool) -> bool {
    is_visible
        || actor.is_some_and(|session| {
            session.user_id == author_id
                || PolicyGuard::has_permission(session, perm::ISSUE_VIEW_ALL)
        })
}

pub fn can_update_issue(
    actor: &AuthSession,
    author_id: UserId,
    current_status: i16,
) -> AppResult<IssueEditRole> {
    let role = issue_edit_role(actor, author_id)?;
    if role == IssueEditRole::Owner && current_status == CLOSED_STATUS {
        return Err(AppError::biz(ErrorCode::BadRequest, "已关闭工单不可修改"));
    }
    Ok(role)
}

pub(super) fn issue_edit_role(actor: &AuthSession, author_id: UserId) -> AppResult<IssueEditRole> {
    if PolicyGuard::has_permission(actor, perm::ISSUE_MANAGE) {
        return Ok(IssueEditRole::Manager);
    }
    PolicyGuard::require_owner_or_permission(actor, author_id, perm::ISSUE_MANAGE)?;
    Ok(IssueEditRole::Owner)
}

pub fn validate_issue_status(status: i16) -> AppResult<()> {
    if !(0..=CLOSED_STATUS).contains(&status) {
        return Err(validation_error("工单状态无效"));
    }
    Ok(())
}

pub(super) fn validate_priority(priority: i16) -> AppResult<()> {
    if !(0..=2).contains(&priority) {
        return Err(validation_error("工单优先级无效"));
    }
    Ok(())
}

pub(super) fn normalize_tags(mut tag_ids: Vec<i64>) -> AppResult<Vec<i64>> {
    if tag_ids.len() > MAX_REQUESTED_TAGS {
        return Err(validation_error("工单标签数量过多"));
    }
    tag_ids.sort_unstable();
    tag_ids.dedup();
    if tag_ids.len() > MAX_DISTINCT_TAGS || tag_ids.first().is_some_and(|id| *id <= 0) {
        return Err(validation_error("工单标签无效"));
    }
    Ok(tag_ids)
}

pub fn validate_issue(
    title: &str,
    description: Option<&str>,
    priority: i16,
    tag_ids: &[i64],
) -> AppResult<()> {
    validate_issue_fields(Some(title), description, Some(priority))?;
    normalize_tags(tag_ids.to_vec())?;
    Ok(())
}

pub(super) fn validate_issue_fields(
    title: Option<&str>,
    description: Option<&str>,
    priority: Option<i16>,
) -> AppResult<()> {
    if title
        .map(str::trim)
        .is_some_and(|text| text.is_empty() || text.chars().count() > 64 || text.contains('\0'))
        || description.is_some_and(|text| text.chars().count() > 10_000 || text.contains('\0'))
    {
        return Err(validation_error("工单标题或描述无效"));
    }
    if let Some(priority) = priority {
        validate_priority(priority)?;
    }
    Ok(())
}

pub fn validate_comment(content: &str, status: i16, manager: bool) -> AppResult<String> {
    if status == CLOSED_STATUS && !manager {
        return Err(AppError::biz(ErrorCode::BadRequest, "已关闭工单不可评论"));
    }
    let text = content.trim();
    if text.is_empty() || text.chars().count() > 10_000 || text.contains('\0') {
        return Err(validation_error("评论长度或格式无效"));
    }
    Ok(text.to_owned())
}
