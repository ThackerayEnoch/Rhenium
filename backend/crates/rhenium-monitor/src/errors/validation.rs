use super::dto::ResolveErrorLogBatchRequest;
use crate::invalid;
use rhenium_core::AppResult;

pub fn normalize_batch(
    mut request: ResolveErrorLogBatchRequest,
) -> AppResult<ResolveErrorLogBatchRequest> {
    let has_filters = request.service.is_some()
        || request.level.is_some()
        || request.error_code.is_some()
        || request.before.is_some();
    if let Some(ids) = request.ids.as_mut() {
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() || ids.len() > 500 || ids.iter().any(|id| *id <= 0) || has_filters {
            return Err(invalid("invalid batch scope"));
        }
    } else if !has_filters {
        return Err(invalid("batch scope is required"));
    }
    if request
        .service
        .as_deref()
        .is_some_and(|v| !matches!(v, "api" | "judger"))
        || request
            .level
            .as_deref()
            .is_some_and(|v| !matches!(v, "WARN" | "ERROR" | "FATAL"))
    {
        return Err(invalid("invalid batch filter"));
    }
    request.error_code = normalize_text(request.error_code, 64)?;
    Ok(request)
}

pub fn normalize_text(raw: Option<String>, max: usize) -> AppResult<Option<String>> {
    let Some(value) = raw else { return Ok(None) };
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return Err(invalid("invalid filter"));
    }
    Ok(Some(value.to_owned()))
}
