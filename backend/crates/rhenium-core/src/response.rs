use crate::error::ErrorCode;
use crate::request_context::current_or_new_trace_id;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct ApiResponse<T> {
    pub code: ErrorCode,
    pub message: String,
    pub data: Option<T>,
    pub trace_id: String,
}

impl<T> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self {
            code: ErrorCode::Ok,
            message: "success".to_owned(),
            data: Some(data),
            trace_id: current_or_new_trace_id(),
        }
    }

    pub fn ok_msg(message: impl Into<String>, data: T) -> Self {
        Self {
            code: ErrorCode::Ok,
            message: message.into(),
            data: Some(data),
            trace_id: current_or_new_trace_id(),
        }
    }
}

impl ApiResponse<()> {
    pub fn empty() -> Self {
        Self {
            code: ErrorCode::Ok,
            message: "success".to_owned(),
            data: None,
            trace_id: current_or_new_trace_id(),
        }
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        (StatusCode::OK, Json(self)).into_response()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct PageData<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
}

impl<T> PageData<T> {
    pub fn new(items: Vec<T>, total: i64, page: u32, page_size: u32) -> Self {
        Self {
            items,
            total,
            page,
            page_size,
        }
    }
}

#[cfg(test)]
mod page_data_tests {
    use super::PageData;

    #[test]
    fn constructor_preserves_existing_response_fields() {
        let page = PageData::new(vec![1, 2], 9, 2, 5);
        assert_eq!(page.items, vec![1, 2]);
        assert_eq!((page.total, page.page, page.page_size), (9, 2, 5));
    }
}
