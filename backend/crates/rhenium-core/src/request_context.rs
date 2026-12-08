use std::convert::Infallible;
use std::future::Future;
use std::net::IpAddr;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use uuid::Uuid;

pub const MAX_REQUEST_ID_LEN: usize = 64;

tokio::task_local! {
    static CURRENT_TRACE_ID: String;
}

pub fn sanitize_request_id(raw: Option<&str>) -> Option<String> {
    let value = raw?.trim();
    if value.is_empty() || value.len() > MAX_REQUEST_ID_LEN {
        return None;
    }
    if value.chars().all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':')
    }) {
        Some(value.to_owned())
    } else {
        None
    }
}

pub fn resolve_request_id(raw: Option<&str>) -> String {
    sanitize_request_id(raw).unwrap_or_else(|| Uuid::now_v7().to_string())
}

pub async fn scope_trace_id<F, T>(trace_id: String, future: F) -> T
where
    F: Future<Output = T>,
{
    CURRENT_TRACE_ID.scope(trace_id, future).await
}

pub fn current_trace_id() -> Option<String> {
    CURRENT_TRACE_ID.try_with(Clone::clone).ok()
}

pub fn current_or_new_trace_id() -> String {
    current_trace_id().unwrap_or_else(|| Uuid::now_v7().to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestContext {
    pub trace_id: String,
    pub client_ip: Option<IpAddr>,
}

impl<S> FromRequestParts<S> for RequestContext
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(parts
            .extensions
            .get::<Self>()
            .cloned()
            .unwrap_or_else(|| Self {
                trace_id: current_or_new_trace_id(),
                client_ip: None,
            }))
    }
}

#[cfg(test)]
mod tests {
    use axum::extract::FromRequestParts;
    use axum::http::Request;
    use uuid::Uuid;

    use super::{
        current_trace_id, resolve_request_id, sanitize_request_id, scope_trace_id, RequestContext,
        MAX_REQUEST_ID_LEN,
    };

    #[test]
    fn sanitizes_ascii_ids_and_rejects_invalid_values() {
        let valid = "Az09-_.:";
        assert_eq!(sanitize_request_id(Some(valid)).as_deref(), Some(valid));
        assert_eq!(resolve_request_id(Some(valid)), valid);
        assert_eq!(
            sanitize_request_id(Some(&"x".repeat(MAX_REQUEST_ID_LEN))).map(|id| id.len()),
            Some(MAX_REQUEST_ID_LEN)
        );
        for invalid in ["", "   ", "has space", "bad\r\nid", "bad\0id", "非ASCII"] {
            assert!(sanitize_request_id(Some(invalid)).is_none());
            let resolved = resolve_request_id(Some(invalid));
            assert!(Uuid::parse_str(&resolved).is_ok());
        }
        let too_long = "x".repeat(65);
        assert!(sanitize_request_id(Some(&too_long)).is_none());
        assert!(Uuid::parse_str(&resolve_request_id(Some(&too_long))).is_ok());
        assert!(sanitize_request_id(None).is_none());
        assert!(Uuid::parse_str(&resolve_request_id(None)).is_ok());
    }

    #[tokio::test]
    async fn task_local_trace_ids_nest_and_do_not_leak_between_tasks() {
        assert!(current_trace_id().is_none());
        let (left, right) = tokio::join!(
            scope_trace_id("left".to_owned(), async {
                tokio::task::yield_now().await;
                current_trace_id()
            }),
            scope_trace_id("right".to_owned(), async {
                tokio::task::yield_now().await;
                current_trace_id()
            })
        );
        assert_eq!(left.as_deref(), Some("left"));
        assert_eq!(right.as_deref(), Some("right"));
        scope_trace_id("outer".to_owned(), async {
            assert_eq!(current_trace_id().as_deref(), Some("outer"));
            scope_trace_id("inner".to_owned(), async {
                assert_eq!(current_trace_id().as_deref(), Some("inner"));
            })
            .await;
            assert_eq!(current_trace_id().as_deref(), Some("outer"));
            let task = tokio::spawn(async { current_trace_id() });
            assert!(task.await.expect("task completes").is_none());
        })
        .await;
        assert!(current_trace_id().is_none());
    }

    #[tokio::test]
    async fn extracts_extension_or_falls_back_to_task_local_context() {
        let context = RequestContext {
            trace_id: "extension-id".to_owned(),
            client_ip: Some("127.0.0.1".parse().expect("valid IP address")),
        };
        let mut parts = Request::new(()).into_parts().0;
        parts.extensions.insert(context.clone());
        let extracted = RequestContext::from_request_parts(&mut parts, &())
            .await
            .expect("infallible extraction");
        assert_eq!(extracted, context);

        let mut parts = Request::new(()).into_parts().0;
        scope_trace_id("scoped-id".to_owned(), async {
            let extracted = RequestContext::from_request_parts(&mut parts, &())
                .await
                .expect("infallible extraction");
            assert_eq!(extracted.trace_id, "scoped-id");
            assert_eq!(extracted.client_ip, None);
        })
        .await;
    }
}
