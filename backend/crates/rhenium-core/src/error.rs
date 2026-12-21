use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;
use utoipa::ToSchema;

use crate::response::ApiResponse;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternalErrorDiagnostic {
    pub trace_id: String,
    pub error_code: ErrorCode,
    pub detail: String,
}

/// Collision-free semantic business error codes synchronized to `contracts/ts/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ErrorCode {
    Ok,

    BadRequest,
    ValidationFailed,
    RateLimitExceeded,
    InternalError,
    ServiceUnavailable,

    AuthUnauthorized,
    AuthInvalidCredentials,
    AuthAccountLocked,
    AuthTokenExpired,
    AuthIpBlocked,
    AuthFirstPasswordRequired,

    PermForbidden,
    PermResourceOwnershipRequired,
    FeatureDisabled,

    UserNotFound,
    RoleNotFound,
    UserAlreadyExists,
    UserPasswordMismatch,
    InitialPasswordModeUnavailable,
    IpStrategyVersionConflict,

    ProblemNotFound,
    ProblemAlreadyExists,
    ProblemHidden,
    ProblemLockedByActiveContest,
    ProblemTestcaseMissing,
    ProblemTestcaseInvalid,
    TagNotFound,
    TagAlreadyExists,

    ContestNotFound,
    ContestNotStarted,
    ContestEnded,
    ContestRegisterClosed,
    ContestAlreadyRegistered,
    ContestPasswordInvalid,
    ContestAccessDenied,
    ContestNotificationNotFound,
    ClarificationNotFound,

    SubmissionNotFound,
    SubmissionLanguageUnsupported,
    SubmissionCodeTooLong,
    JudgeSandboxError,
    JudgeCompileFailed,

    FileNotFound,
    FilePathInvalid,
    NoticeNotFound,
    NoticeAlreadyExists,
    ConfigNotFound,
    ConfigRevisionConflict,
    IssueNotFound,
    ErrorLogNotFound,
}

impl ErrorCode {
    pub const fn default_http_status(self) -> StatusCode {
        match self {
            Self::Ok => StatusCode::OK,
            Self::BadRequest
            | Self::ValidationFailed
            | Self::UserPasswordMismatch
            | Self::InitialPasswordModeUnavailable
            | Self::ProblemTestcaseInvalid
            | Self::SubmissionLanguageUnsupported
            | Self::SubmissionCodeTooLong
            | Self::JudgeCompileFailed
            | Self::FilePathInvalid => StatusCode::BAD_REQUEST,

            Self::AuthUnauthorized | Self::AuthInvalidCredentials | Self::AuthTokenExpired => {
                StatusCode::UNAUTHORIZED
            }

            Self::AuthAccountLocked
            | Self::AuthIpBlocked
            | Self::AuthFirstPasswordRequired
            | Self::PermForbidden
            | Self::FeatureDisabled
            | Self::PermResourceOwnershipRequired
            | Self::ProblemHidden
            | Self::ProblemLockedByActiveContest
            | Self::ContestNotStarted
            | Self::ContestEnded
            | Self::ContestRegisterClosed
            | Self::ContestPasswordInvalid
            | Self::ContestAccessDenied => StatusCode::FORBIDDEN,

            Self::UserNotFound
            | Self::RoleNotFound
            | Self::ProblemNotFound
            | Self::ProblemTestcaseMissing
            | Self::TagNotFound
            | Self::ContestNotFound
            | Self::ContestNotificationNotFound
            | Self::ClarificationNotFound
            | Self::SubmissionNotFound
            | Self::FileNotFound
            | Self::NoticeNotFound
            | Self::IssueNotFound
            | Self::ErrorLogNotFound
            | Self::ConfigNotFound => StatusCode::NOT_FOUND,

            Self::UserAlreadyExists
            | Self::IpStrategyVersionConflict
            | Self::ConfigRevisionConflict
            | Self::ProblemAlreadyExists
            | Self::TagAlreadyExists
            | Self::ContestAlreadyRegistered
            | Self::NoticeAlreadyExists => StatusCode::CONFLICT,
            Self::RateLimitExceeded => StatusCode::TOO_MANY_REQUESTS,
            Self::InternalError | Self::JudgeSandboxError => StatusCode::INTERNAL_SERVER_ERROR,
            Self::ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{code:?}: {message}")]
    Business {
        code: ErrorCode,
        message: String,
        details: Option<serde_json::Value>,
    },

    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    pub fn biz(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::Business {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn biz_with_details(
        code: ErrorCode,
        message: impl Into<String>,
        details: serde_json::Value,
    ) -> Self {
        Self::Business {
            code,
            message: message.into(),
            details: Some(details),
        }
    }

    pub fn internal(err: impl std::fmt::Display) -> Self {
        Self::Internal(err.to_string())
    }

    fn into_response_parts(
        self,
    ) -> (
        StatusCode,
        ApiResponse<serde_json::Value>,
        Option<InternalErrorDiagnostic>,
    ) {
        let trace_id = crate::request_context::current_or_new_trace_id();

        match self {
            Self::Business {
                code,
                message,
                details,
            } => (
                code.default_http_status(),
                ApiResponse {
                    code,
                    message,
                    data: details,
                    trace_id,
                },
                None,
            ),
            Self::Internal(err_msg) => {
                tracing::error!(trace_id = %trace_id, error = %err_msg, "Unhandled internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiResponse {
                        code: ErrorCode::InternalError,
                        message: "服务器内部错误，请凭 trace_id 联系管理员".to_owned(),
                        data: None,
                        trace_id: trace_id.clone(),
                    },
                    Some(InternalErrorDiagnostic {
                        trace_id,
                        error_code: ErrorCode::InternalError,
                        detail: err_msg,
                    }),
                )
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, body, diagnostic) = self.into_response_parts();
        let mut response = (status, Json(body)).into_response();
        if let Some(diagnostic) = diagnostic {
            response.extensions_mut().insert(diagnostic);
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::{AppError, ErrorCode};
    use axum::http::StatusCode;

    #[test]
    fn error_log_not_found_has_semantic_code_and_status() {
        let (status, body, diagnostic) =
            AppError::biz(ErrorCode::ErrorLogNotFound, "missing error log").into_response_parts();
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            serde_json::to_value(body).unwrap()["code"],
            "ERROR_LOG_NOT_FOUND"
        );
        assert!(diagnostic.is_none());
    }

    #[test]
    fn contest_errors_have_semantic_http_statuses() {
        for (code, expected) in [
            (ErrorCode::ContestAccessDenied, StatusCode::FORBIDDEN),
            (
                ErrorCode::ContestNotificationNotFound,
                StatusCode::NOT_FOUND,
            ),
            (ErrorCode::ClarificationNotFound, StatusCode::NOT_FOUND),
        ] {
            assert_eq!(code.default_http_status(), expected);
        }
    }

    #[test]
    fn internal_errors_hide_sensitive_text_and_return_generic_envelope() {
        let (status, body, diagnostic) =
            AppError::internal("sensitive postgres password or stack trace").into_response_parts();
        let encoded = serde_json::to_string(&body).expect("ApiResponse serializes");

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body.code, ErrorCode::InternalError);
        assert!(body.data.is_none());
        assert!(!body.trace_id.is_empty());
        assert!(!encoded.contains("sensitive postgres password or stack trace"));
        assert_eq!(
            diagnostic.as_ref().map(|value| value.detail.as_str()),
            Some("sensitive postgres password or stack trace")
        );
    }

    #[test]
    fn business_errors_map_statuses_and_preserve_details() {
        let cases = [
            (ErrorCode::BadRequest, StatusCode::BAD_REQUEST),
            (ErrorCode::AuthUnauthorized, StatusCode::UNAUTHORIZED),
            (ErrorCode::PermForbidden, StatusCode::FORBIDDEN),
            (ErrorCode::UserNotFound, StatusCode::NOT_FOUND),
            (ErrorCode::RoleNotFound, StatusCode::NOT_FOUND),
            (ErrorCode::TagNotFound, StatusCode::NOT_FOUND),
            (ErrorCode::ProblemAlreadyExists, StatusCode::CONFLICT),
            (ErrorCode::TagAlreadyExists, StatusCode::CONFLICT),
            (ErrorCode::ConfigNotFound, StatusCode::NOT_FOUND),
            (ErrorCode::NoticeAlreadyExists, StatusCode::CONFLICT),
            (ErrorCode::UserAlreadyExists, StatusCode::CONFLICT),
            (ErrorCode::RateLimitExceeded, StatusCode::TOO_MANY_REQUESTS),
            (
                ErrorCode::ServiceUnavailable,
                StatusCode::SERVICE_UNAVAILABLE,
            ),
        ];

        for (code, expected_status) in cases {
            let (status, body, diagnostic) = AppError::biz_with_details(
                code,
                "business error",
                serde_json::json!({"field": "name"}),
            )
            .into_response_parts();
            assert_eq!(status, expected_status);
            assert_eq!(body.code, code);
            assert_eq!(body.data, Some(serde_json::json!({"field": "name"})));
            assert!(!body.trace_id.is_empty());
            assert!(diagnostic.is_none());

            let (status, body, diagnostic) =
                AppError::biz(code, "business error").into_response_parts();
            assert_eq!(status, expected_status);
            assert_eq!(body.code, code);
            assert!(body.data.is_none());
            assert!(!body.trace_id.is_empty());
            assert!(diagnostic.is_none());
        }
    }

    #[tokio::test]
    async fn responses_share_scoped_trace_and_only_internal_errors_attach_diagnostics() {
        use super::InternalErrorDiagnostic;
        use crate::request_context::scope_trace_id;
        use axum::body::to_bytes;
        use axum::response::IntoResponse;

        scope_trace_id("req-trace-001".to_owned(), async {
            let success = crate::ApiResponse::ok("ok");
            let empty = crate::ApiResponse::empty();
            let (business_status, business_body, _) =
                AppError::biz(ErrorCode::BadRequest, "bad").into_response_parts();
            let (internal_status, internal_body, diagnostic) =
                AppError::internal("db secret").into_response_parts();
            for trace_id in [
                success.trace_id,
                empty.trace_id,
                business_body.trace_id,
                internal_body.trace_id,
            ] {
                assert_eq!(trace_id, "req-trace-001");
            }
            assert_eq!(business_status, StatusCode::BAD_REQUEST);
            assert_eq!(internal_status, StatusCode::INTERNAL_SERVER_ERROR);
            let diagnostic = diagnostic.expect("internal diagnostic exists");
            assert_eq!(diagnostic.trace_id, "req-trace-001");
            assert_eq!(diagnostic.error_code, ErrorCode::InternalError);
            assert_eq!(diagnostic.detail, "db secret");

            let internal_response = AppError::internal("db secret").into_response();
            let attached = internal_response
                .extensions()
                .get::<InternalErrorDiagnostic>();
            let attached = attached.expect("internal diagnostic is attached");
            assert_eq!(attached.trace_id, "req-trace-001");
            assert_eq!(attached.error_code, ErrorCode::InternalError);
            assert_eq!(attached.detail, "db secret");
            let body = to_bytes(internal_response.into_body(), usize::MAX)
                .await
                .expect("body reads");
            assert!(!String::from_utf8_lossy(&body).contains("db secret"));
            let business_response = AppError::biz(ErrorCode::BadRequest, "bad").into_response();
            assert!(business_response
                .extensions()
                .get::<InternalErrorDiagnostic>()
                .is_none());
        })
        .await;
    }
}
