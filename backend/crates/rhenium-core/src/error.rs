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
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let trace_id = Uuid::now_v7().to_string();

        match self {
            Self::Business {
                code,
                message,
                details,
            } => {
                let status = code.default_http_status();
                let body = ApiResponse {
                    code,
                    message,
                    data: details,
                    trace_id,
                };
                (status, Json(body)).into_response()
            }
            Self::Internal(err_msg) => {
                tracing::error!(trace_id = %trace_id, error = %err_msg, "Unhandled internal error");
                let body: ApiResponse<()> = ApiResponse {
                    code: ErrorCode::InternalError,
                    message: "服务器内部错误，请凭 trace_id 联系管理员".to_owned(),
                    data: None,
                    trace_id,
                };
                (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response()
            }
        }
    }
}
