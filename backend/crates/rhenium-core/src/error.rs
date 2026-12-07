use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::response::ApiResponse;

pub type AppResult<T> = Result<T, AppError>;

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

    PermForbidden,
    PermResourceOwnershipRequired,

    UserNotFound,
    UserAlreadyExists,
    UserPasswordMismatch,

    ProblemNotFound,
    ProblemHidden,
    ProblemLockedByActiveContest,
    ProblemTestcaseMissing,
    ProblemTestcaseInvalid,

    ContestNotFound,
    ContestNotStarted,
    ContestEnded,
    ContestRegisterClosed,
    ContestAlreadyRegistered,
    ContestPasswordInvalid,

    SubmissionNotFound,
    SubmissionLanguageUnsupported,
    SubmissionCodeTooLong,
    JudgeSandboxError,
    JudgeCompileFailed,

    FileNotFound,
    FilePathInvalid,
    NoticeNotFound,
    IssueNotFound,
}

impl ErrorCode {
    pub const fn default_http_status(self) -> StatusCode {
        match self {
            Self::Ok => StatusCode::OK,
            Self::BadRequest
            | Self::ValidationFailed
            | Self::UserPasswordMismatch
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
            | Self::PermForbidden
            | Self::PermResourceOwnershipRequired
            | Self::ProblemHidden
            | Self::ProblemLockedByActiveContest
            | Self::ContestNotStarted
            | Self::ContestEnded
            | Self::ContestRegisterClosed
            | Self::ContestPasswordInvalid => StatusCode::FORBIDDEN,

            Self::UserNotFound
            | Self::ProblemNotFound
            | Self::ProblemTestcaseMissing
            | Self::ContestNotFound
            | Self::SubmissionNotFound
            | Self::FileNotFound
            | Self::NoticeNotFound
            | Self::IssueNotFound => StatusCode::NOT_FOUND,

            Self::UserAlreadyExists | Self::ContestAlreadyRegistered => StatusCode::CONFLICT,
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

    fn into_response_parts(self) -> (StatusCode, ApiResponse<serde_json::Value>) {
        let trace_id = Uuid::now_v7().to_string();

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
            ),
            Self::Internal(err_msg) => {
                tracing::error!(trace_id = %trace_id, error = %err_msg, "Unhandled internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiResponse {
                        code: ErrorCode::InternalError,
                        message: "服务器内部错误，请凭 trace_id 联系管理员".to_owned(),
                        data: None,
                        trace_id,
                    },
                )
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, body) = self.into_response_parts();
        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::{AppError, ErrorCode};
    use axum::http::StatusCode;

    #[test]
    fn internal_errors_hide_sensitive_text_and_return_generic_envelope() {
        let (status, body) =
            AppError::internal("sensitive postgres password or stack trace").into_response_parts();
        let encoded = serde_json::to_string(&body).expect("ApiResponse serializes");

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body.code, ErrorCode::InternalError);
        assert!(body.data.is_none());
        assert!(!body.trace_id.is_empty());
        assert!(!encoded.contains("sensitive postgres password or stack trace"));
    }

    #[test]
    fn business_errors_map_statuses_and_preserve_details() {
        let cases = [
            (ErrorCode::BadRequest, StatusCode::BAD_REQUEST),
            (ErrorCode::AuthUnauthorized, StatusCode::UNAUTHORIZED),
            (ErrorCode::PermForbidden, StatusCode::FORBIDDEN),
            (ErrorCode::UserNotFound, StatusCode::NOT_FOUND),
            (ErrorCode::UserAlreadyExists, StatusCode::CONFLICT),
            (ErrorCode::RateLimitExceeded, StatusCode::TOO_MANY_REQUESTS),
            (
                ErrorCode::ServiceUnavailable,
                StatusCode::SERVICE_UNAVAILABLE,
            ),
        ];

        for (code, expected_status) in cases {
            let (status, body) = AppError::biz_with_details(
                code,
                "business error",
                serde_json::json!({"field": "name"}),
            )
            .into_response_parts();
            assert_eq!(status, expected_status);
            assert_eq!(body.code, code);
            assert_eq!(body.data, Some(serde_json::json!({"field": "name"})));
            assert!(!body.trace_id.is_empty());

            let (status, body) = AppError::biz(code, "business error").into_response_parts();
            assert_eq!(status, expected_status);
            assert_eq!(body.code, code);
            assert!(body.data.is_none());
            assert!(!body.trace_id.is_empty());
        }
    }
}
