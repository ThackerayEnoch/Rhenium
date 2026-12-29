use super::*;
use axum::http::{request::Builder, HeaderValue};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::Extension;
use rhenium_auth::{build_session_cookie, RequestTransport, SessionConfig, SessionCookieSecure};
use rhenium_core::AppResult;

const HOST: &str = "contest.example.test";
const LOGIN: &str = "/api/auth/login";
const LOGOUT: &str = "/api/auth/logout";
const PROFILE: &str = "/api/users/me";

fn cookie_governance(trust_proxy_headers: bool) -> (http::HttpGovernance, SystemErrorLogWorker) {
    let (_, logger, worker, _) = governance();
    let config = HttpConfig {
        trust_proxy_headers,
        ..HttpConfig::default()
    };
    let governance = http::HttpGovernance::from_config(
        &config,
        logger,
        rhenium_infra::metrics::ApiMetrics::new(),
    )
    .unwrap();
    (governance, worker)
}

fn auto_store() -> SessionStore {
    SessionStore::in_memory_with_config(SessionConfig {
        cookie_secure: SessionCookieSecure::Auto,
        ..SessionConfig::default()
    })
    .unwrap()
}

#[tokio::test]
async fn governance_attaches_transport_with_ordered_trusted_headers_and_uri_fallback() {
    let invalid_utf8 = HeaderValue::from_bytes(&[0xff]).unwrap();
    let cases: &[(bool, &str, &[HeaderValue], bool)] = &[
        (true, "/", &[HeaderValue::from_static("HTTPS")], true),
        (
            true,
            "https://example.test/",
            &[HeaderValue::from_static("hTtP")],
            false,
        ),
        (true, "/", &[HeaderValue::from_static("https, http")], true),
        (
            true,
            "https://example.test/",
            &[HeaderValue::from_static(" http , https")],
            false,
        ),
        (
            true,
            "/",
            &[
                HeaderValue::from_static("  , "),
                HeaderValue::from_static("https"),
                HeaderValue::from_static("http"),
            ],
            true,
        ),
        (
            true,
            "/",
            &[
                HeaderValue::from_static("http"),
                HeaderValue::from_static("https"),
            ],
            false,
        ),
        (
            true,
            "/",
            &[invalid_utf8.clone(), HeaderValue::from_static("https")],
            true,
        ),
        (true, "https://example.test/", &[invalid_utf8], true),
        (
            true,
            "https://example.test/",
            &[HeaderValue::from_static("unknown, http")],
            true,
        ),
        (
            true,
            "http://example.test/",
            &[
                HeaderValue::from_static("unknown"),
                HeaderValue::from_static("https"),
            ],
            false,
        ),
        (true, "https://example.test/", &[], true),
        (true, "/", &[], false),
        (false, "/", &[HeaderValue::from_static("https")], false),
        (
            false,
            "https://example.test/",
            &[HeaderValue::from_static("http")],
            true,
        ),
    ];
    for &(trusted, uri, forwarded, expected) in cases {
        let (governance, _worker) = cookie_governance(trusted);
        let router = http::apply_http_governance(
            Router::new().route(
                "/",
                get(
                    |Extension(transport): Extension<RequestTransport>| async move {
                        transport.is_https.to_string()
                    },
                ),
            ),
            governance,
        );
        let mut request = Request::get(uri);
        for value in forwarded {
            request = request.header("x-forwarded-proto", value);
        }
        let response = router
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            to_bytes(response.into_body(), usize::MAX).await.unwrap(),
            expected.to_string(),
            "trusted={trusted}, uri={uri}, forwarded={forwarded:?}",
        );
    }
}

async fn logout_app() -> (Router, SessionStore, SystemErrorLogWorker) {
    let (governance, worker) = cookie_governance(true);
    let store = auto_store();
    let mut state = user_route_state().await;
    state.sessions = store.clone();
    let routes = Router::new().nest(
        "/api/auth",
        rhenium_user::auth_public_routes::<UserRouteState>(),
    );
    let router = http::apply_http_governance(routes.with_state(state), governance);
    (router, store, worker)
}

async fn issue_tokens(store: &SessionStore, count: i64) -> Vec<String> {
    let mut tokens = Vec::new();
    for id in 1..=count {
        let issued = store
            .issue_session(&test_session(id, "cookie_user", &[], &[]))
            .await
            .unwrap();
        tokens.push(issued.token);
    }
    tokens
}

fn with_cookies(mut request: Builder, tokens: &[String]) -> Builder {
    for token in tokens {
        request = request.header(header::COOKIE, format!("Authorization={token}"));
    }
    request
}

async fn send(router: &Router, request: Builder) -> axum::response::Response {
    router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

fn assert_clear_cookie(response: &axum::response::Response, secure: bool) {
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .count(),
        1
    );
    let suffix = if secure { "; Secure" } else { "" };
    assert_eq!(
        response.headers()[header::SET_COOKIE],
        format!("Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{suffix}"),
    );
}

async fn assert_error_without_clear(
    response: axum::response::Response,
    status: StatusCode,
    code: &str,
) {
    assert_eq!(response.status(), status);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    assert_eq!(json_body(response).await["code"], code);
}

#[tokio::test]
async fn logout_bearer_only_even_with_nine_cookies_and_clears_only_on_success() {
    let (router, store, _worker) = logout_app().await;
    let tokens = issue_tokens(&store, 10).await;
    let (bearer, cookies) = tokens.split_first().unwrap();
    let request = || {
        with_cookies(
            Request::post(LOGOUT)
                .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                .header("x-forwarded-proto", "https"),
            cookies,
        )
    };
    store.set_logout_failure_for_test(bearer, true).unwrap();
    let failed = send(&router, request()).await;
    assert_error_without_clear(
        failed,
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
    )
    .await;
    assert!(store.get_session(bearer).await.unwrap().is_some());
    store.set_logout_failure_for_test(bearer, false).unwrap();
    assert_clear_cookie(&send(&router, request()).await, true);
    assert!(store.get_session(bearer).await.unwrap().is_none());
    for token in cookies {
        assert!(store.get_session(token).await.unwrap().is_some());
    }
}

#[tokio::test]
async fn logout_deduplicates_eight_distinct_cookies_and_rejects_nine_before_any_revocation() {
    let (router, store, _worker) = logout_app().await;
    let tokens = issue_tokens(&store, 9).await;
    let response = send(&router, with_cookies(Request::post(LOGOUT), &tokens)).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    let error = json_body(response).await;
    assert_eq!(error["code"], "BAD_REQUEST");
    assert_eq!(
        error["message"],
        "检测到过多重复登录 Cookie，请清理浏览器站点 Cookie 后重试"
    );
    for token in &tokens {
        assert!(store.get_session(token).await.unwrap().is_some());
    }

    let request = Request::post(LOGOUT)
        .header("x-forwarded-proto", "http")
        .header(header::AUTHORIZATION, "Bearer ")
        .header(
            header::COOKIE,
            format!("Authorization= ; Authorization={};", tokens[0]).repeat(9),
        );
    assert_clear_cookie(
        &send(&router, with_cookies(request, &tokens[..8])).await,
        false,
    );
    for token in &tokens[..8] {
        assert!(store.get_session(token).await.unwrap().is_none());
    }
    assert!(store.get_session(&tokens[8]).await.unwrap().is_some());
}

#[tokio::test]
async fn logout_revokes_remaining_cookies_after_mid_list_error_and_can_be_retried() {
    let (router, store, _worker) = logout_app().await;
    let tokens = issue_tokens(&store, 3).await;
    let request = || {
        with_cookies(
            Request::post(LOGOUT).header("x-forwarded-proto", "https"),
            &tokens,
        )
    };
    store.set_logout_failure_for_test(&tokens[1], true).unwrap();
    let response = send(&router, request()).await;
    assert_error_without_clear(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
    )
    .await;
    for (i, token) in tokens.iter().enumerate() {
        assert_eq!(store.get_session(token).await.unwrap().is_some(), i == 1);
    }

    store
        .set_logout_failure_for_test(&tokens[1], false)
        .unwrap();
    assert_clear_cookie(&send(&router, request()).await, true);
    for token in &tokens {
        assert!(store.get_session(token).await.unwrap().is_none());
    }
}

#[tokio::test]
async fn logout_without_credentials_clears_root_cookie_in_either_transport() {
    let (router, _, _worker) = logout_app().await;
    for (scheme, secure) in [("http", false), ("https", true)] {
        let response = send(
            &router,
            Request::post(LOGOUT).header("x-forwarded-proto", scheme),
        )
        .await;
        assert_clear_cookie(&response, secure);
    }
}

#[derive(Default)]
struct HostCookieJar {
    authorization: Option<(String, bool)>,
}

impl HostCookieJar {
    // RFC 6265bis §5.7 step 16 for the host-only Authorization cookie at Path=/.
    // Same name, host and root path guarantee a match in the overlay check.
    fn accept(&mut self, scheme: &str, cookie: &HeaderValue) -> bool {
        let mut attributes = cookie.to_str().unwrap().split(';').map(str::trim);
        let pair = attributes.next().unwrap();
        assert!(pair.starts_with("Authorization="));
        let attributes: Vec<_> = attributes.collect();
        assert!(attributes.contains(&"Path=/"));
        assert!(!attributes.iter().any(|attr| attr.starts_with("Domain=")));
        let secure = attributes
            .iter()
            .any(|attr| attr.eq_ignore_ascii_case("Secure"));
        if scheme == "http"
            && (secure
                || self
                    .authorization
                    .as_ref()
                    .is_some_and(|(_, secure)| *secure))
        {
            return false;
        }
        self.authorization = Some((pair.to_owned(), secure));
        true
    }

    fn request(&self, method: &str, path: &str, scheme: &str) -> Builder {
        let request = Request::builder()
            .method(method)
            .uri(format!("http://{HOST}{path}"))
            .header("x-forwarded-proto", scheme);
        match &self.authorization {
            Some((cookie, secure)) if !secure || scheme == "https" => {
                request.header(header::COOKIE, cookie)
            }
            _ => request,
        }
    }
}

async fn issue_cookie_for_test(
    axum::extract::State(store): axum::extract::State<SessionStore>,
    Extension(transport): Extension<RequestTransport>,
) -> AppResult<impl IntoResponse> {
    // Stand in for database-backed login after credentials have been verified.
    let user = test_session(66, "cookie_user", &[], &[]);
    let session = store.issue_session(&user).await?;
    let cookie = build_session_cookie(&session.token, store.config(), transport.is_https)?;
    Ok((
        [(header::SET_COOKIE, cookie)],
        ApiResponse::ok(user.user_id),
    ))
}

async fn assert_jar_login(router: &Router, jar: &mut HostCookieJar, scheme: &str, accepted: bool) {
    let response = send(router, jar.request("POST", LOGIN, scheme)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = &response.headers()[header::SET_COOKIE];
    assert_eq!(
        cookie.to_str().unwrap().ends_with("; Secure"),
        scheme == "https"
    );
    assert_eq!(jar.accept(scheme, cookie), accepted);
    assert_eq!(json_body(response).await["data"], 66);
}

async fn assert_jar_identity(router: &Router, jar: &HostCookieJar, scheme: &str) {
    let response = send(router, jar.request("GET", PROFILE, scheme)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json_body(response).await["data"], 66);
}

#[tokio::test]
async fn auto_cookie_jar_accepts_http_and_https_and_blocks_same_host_downgrade() {
    let (governance, _worker) = cookie_governance(true);
    let store = auto_store();
    let router = app(
        store.clone(),
        route_tiers_with_public(
            Router::new()
                .route(LOGIN, post(issue_cookie_for_test))
                .with_state(store),
            None,
            Router::new().route(
                PROFILE,
                get(|CurrentUser(user): CurrentUser| async move { ApiResponse::ok(user.user_id) }),
            ),
            Router::new(),
        ),
        governance,
    );
    let mut clean_http = HostCookieJar::default();
    assert_jar_login(&router, &mut clean_http, "http", true).await;
    assert_jar_identity(&router, &clean_http, "http").await;

    let mut jar = HostCookieJar::default();
    assert_jar_login(&router, &mut jar, "https", true).await;
    assert_jar_identity(&router, &jar, "https").await;

    let previous = jar.authorization.clone();
    assert_jar_login(&router, &mut jar, "http", false).await;
    assert_eq!(jar.authorization, previous);
    let follow_up = send(&router, jar.request("GET", PROFILE, "http")).await;
    assert_error_without_clear(follow_up, StatusCode::UNAUTHORIZED, "AUTH_UNAUTHORIZED").await;

    assert_jar_login(&router, &mut jar, "https", true).await;
    assert_jar_identity(&router, &jar, "https").await;
    jar = HostCookieJar::default();
    assert_jar_login(&router, &mut jar, "http", true).await;
    assert_jar_identity(&router, &jar, "http").await;
}
