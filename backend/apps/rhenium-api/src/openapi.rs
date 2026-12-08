use rhenium_auth::AuthSession;
use rhenium_contest::ContestSummaryDto;
use rhenium_core::{ErrorCode, JudgeTaskMessage};
use rhenium_problem::ProblemSummaryDto;
use rhenium_user::UserProfileDto;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer_auth",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("opaque")
                    .description(Some("Bearer session token in Authorization header"))
                    .build(),
            ),
        );
        components.add_security_scheme(
            "cookie_auth",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
                "Authorization",
                "Session token in Authorization cookie",
            ))),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Rhenium OJ API",
        version = "0.1.0",
        description = "Rhenium modular Rust backend OpenAPI 3.1 contract (Single Source of Truth for frontend TS codegen)."
    ),
    paths(
        rhenium_user::ping_user,
        rhenium_problem::ping_problem,
        rhenium_contest::ping_contest,
        rhenium_submission::ping_submission,
        rhenium_monitor::ping_monitor,
    ),
    components(schemas(
        ErrorCode,
        AuthSession,
        UserProfileDto,
        ProblemSummaryDto,
        ContestSummaryDto,
        JudgeTaskMessage,
    )),
    modifiers(&SecurityAddon)
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::{ApiDoc, SecurityAddon};
    use serde_json::Value;
    use utoipa::{Modify, OpenApi};

    #[test]
    fn security_schemes_and_operation_requirements_are_declared() {
        let document: Value = serde_json::to_value(ApiDoc::openapi()).expect("OpenAPI serializes");
        assert_eq!(
            document["components"]["securitySchemes"]["bearer_auth"]["type"],
            "http"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["bearer_auth"]["scheme"],
            "bearer"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["cookie_auth"]["type"],
            "apiKey"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["cookie_auth"]["in"],
            "cookie"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["cookie_auth"]["name"],
            "Authorization"
        );
        for path in ["/api/submission/ping", "/api/admin/monitor/ping"] {
            let security = document["paths"][path]["get"]["security"]
                .as_array()
                .expect("protected security requirements");
            assert!(security
                .iter()
                .any(|entry| entry == &serde_json::json!({"bearer_auth": []})));
            assert!(security
                .iter()
                .any(|entry| entry == &serde_json::json!({"cookie_auth": []})));
        }
        for path in ["/api/user/ping", "/api/problem/ping", "/api/contest/ping"] {
            assert!(document["paths"][path]["get"].get("security").is_none());
        }
    }

    #[test]
    fn security_addon_creates_components_when_document_has_none() {
        let mut document = utoipa::openapi::OpenApiBuilder::new().build();
        SecurityAddon.modify(&mut document);
        let components = document.components.expect("security components");
        assert!(components.security_schemes.contains_key("bearer_auth"));
        assert!(components.security_schemes.contains_key("cookie_auth"));
    }
}
