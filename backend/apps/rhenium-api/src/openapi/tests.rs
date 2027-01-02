use super::{ApiDoc, SecurityAddon};
use serde_json::Value;
use utoipa::{Modify, OpenApi};

#[test]
fn operation_ids_are_unique_and_protected_operations_keep_their_ids() {
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut operation_counts = std::collections::HashMap::<&str, usize>::new();
    let mut monitor_ids = std::collections::HashSet::new();
    for (path, item) in document["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            if !matches!(
                method.as_str(),
                "get" | "post" | "put" | "patch" | "delete" | "head" | "options" | "trace"
            ) {
                continue;
            }
            let id = operation["operationId"].as_str().unwrap();
            assert!(!id.is_empty(), "empty operationId for {method} {path}");
            *operation_counts.entry(id).or_default() += 1;
            assert_eq!(
                operation_counts[id], 1,
                "duplicate operationId {id} for {method} {path}"
            );
            if path.starts_with("/api/admin/monitor/") {
                assert!(id.starts_with("monitor_"), "{method} {path}");
                assert!(monitor_ids.insert(id), "duplicate monitor operationId {id}");
            }
        }
    }
    assert_eq!(operation_counts.values().sum::<usize>(), 125);
    assert_eq!(monitor_ids.len(), 8);
    for id in monitor_ids {
        assert_eq!(operation_counts[id], 1, "monitor operationId {id} collides");
    }
    let protected = serde_json::json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    for (path, id) in [
        ("/api/admin/problems/compile-spj", "compile_spj"),
        (
            "/api/admin/problems/compile-interactive",
            "compile_interactive",
        ),
        (
            "/api/admin/contests/{id}/participants/batch-remove",
            "remove_participants",
        ),
    ] {
        let operation = &document["paths"][path]["post"];
        assert_eq!(operation["operationId"], id, "POST {path}");
        assert_eq!(operation["security"], protected, "POST {path}");
        assert_eq!(operation_counts[id], 1, "operationId {id} collides");
    }
    let export = &document["paths"]["/api/admin/contests/{id}/submissions/export"]["get"];
    assert_eq!(export["operationId"], "export_contest_submissions");
    assert_eq!(export["security"], protected);
    assert!(export["parameters"].as_array().is_some_and(|parameters| {
        parameters
            .iter()
            .any(|parameter| parameter["name"] == "scope")
    }));
    assert!(export["responses"]["200"]["content"]["application/zip"].is_object());
    for header in [
        "Content-Disposition",
        "Cache-Control",
        "X-Content-Type-Options",
    ] {
        assert!(export["responses"]["200"]["headers"][header].is_object());
    }
    assert!(export["responses"]["400"].is_object());
    assert!(export["responses"]["401"].is_object());
    assert!(export["responses"]["403"].is_object());
    assert!(export["responses"]["404"].is_object());
    assert!(export["responses"]["429"].is_object());
}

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
    let protected = serde_json::json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    let public_paths = [
        "/api/auth/login",
        "/api/auth/login/legacy",
        "/api/auth/register",
        "/api/auth/logout",
    ];
    let paths = document["paths"].as_object().unwrap();
    for path in public_paths {
        assert!(paths[path]["post"].is_object(), "POST {path}");
    }
    for (path, methods) in paths {
        for (method, operation) in methods.as_object().unwrap() {
            if (method == "post" && public_paths.contains(&path.as_str()))
                || (method == "get"
                    && matches!(
                        path.as_str(),
                        "/api/auth/registration-policy" | "/api/auth/site-info"
                    ))
            {
                assert!(operation.get("security").is_none(), "{method} {path}");
            } else {
                assert_eq!(operation["security"], protected, "{method} {path}");
            }
        }
    }
    assert!(document["paths"].get("/api/user/ping").is_none());
    assert!(document["paths"].get("/api/contest/ping").is_none());
    assert!(document["components"]["schemas"]
        .get("ContestSummaryDto")
        .is_none());
    assert!(document["components"]["schemas"]
        .get("UserProfileDto")
        .is_none());
    let operation_count: usize = document["paths"]
        .as_object()
        .unwrap()
        .values()
        .map(|path| path.as_object().unwrap().len())
        .sum();
    assert_eq!(paths.len(), 104);
    assert_eq!(operation_count, 125);
    let list = &paths["/api/admin/ip-strategies"]["get"];
    assert_eq!(list["security"], protected);
    assert_eq!(list["operationId"], "list_ip_strategies");
    let put = &paths["/api/admin/users/{id}/ip-strategy"]["put"];
    assert_eq!(put["security"], protected);
    assert!(put["responses"]["409"].is_object());
    let batch = &paths["/api/admin/users/import"]["post"]["responses"];
    assert!(batch["201"]["headers"]["Cache-Control"].is_object());
    assert!(batch["400"].is_object() && batch["403"].is_object() && batch["409"].is_object());
    let preflight = &paths["/api/admin/users/import/check"]["post"];
    assert_eq!(preflight["operationId"], "check_import_users");
    assert_eq!(
        preflight["responses"]["200"]["headers"]["Cache-Control"]["description"],
        "no-store"
    );
    for status in ["400", "401", "403"] {
        assert!(preflight["responses"][status].is_object());
    }
    let reveal = &paths["/api/admin/users/default-password"]["get"];
    assert_eq!(reveal["operationId"], "get_default_password");
    let reveal_responses = &reveal["responses"];
    assert_eq!(
        reveal_responses["200"]["headers"]["Cache-Control"]["description"],
        "no-store"
    );
    for status in ["400", "401", "403"] {
        assert!(reveal_responses[status].is_object());
    }
    let first_change = &paths["/api/users/me/password/first"]["put"]["responses"];
    assert!(first_change["200"]["headers"]["Set-Cookie"].is_object());
    assert!(paths["/api/users/me"]["get"]["responses"]["403"].is_object());
    let schemas = &document["components"]["schemas"];
    let request = &schemas["BatchImportConflictCheckRequest"];
    assert_eq!(request["additionalProperties"], false);
    assert_eq!(request["properties"]["items"]["minItems"], 1);
    assert_eq!(request["properties"]["items"]["maxItems"], 2000);
    let item = &schemas["BatchImportConflictCheckItem"];
    assert_eq!(item["additionalProperties"], false);
    assert_eq!(item["required"], serde_json::json!(["username"]));
    assert_eq!(item["properties"].as_object().unwrap().len(), 3);
    assert_eq!(
        schemas["AdminDefaultPasswordDto"]["properties"]["password"]["type"],
        "string"
    );
    assert_eq!(
        schemas["BatchImportUsersRequest"]["properties"]["initial_password"]["writeOnly"],
        true
    );
    assert!(schemas["LoginUserDto"]["properties"]["first_password_required"].is_object());
    assert!(document["paths"].get("/api/admin/monitor/ping").is_none());
}

#[test]
fn testcase_reorder_documents_the_protected_put_and_strict_request() -> serde_json::Result<()> {
    let document = serde_json::to_value(ApiDoc::openapi())?;
    let reorder = &document["paths"]["/api/admin/problems/{id}/testcases/reorder"]["put"];
    assert_eq!(reorder["operationId"], "testcase_reorder");
    assert_eq!(
        reorder["security"],
        serde_json::json!([{"bearer_auth": []}, {"cookie_auth": []}])
    );
    assert_eq!(
        reorder["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/TestcaseReorderRequest"
    );
    assert!(reorder["responses"]["200"]["content"]["application/json"].is_object());
    let schema = &document["components"]["schemas"]["TestcaseReorderRequest"];
    assert_eq!(schema["required"], serde_json::json!(["case_ids"]));
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["properties"]["case_ids"]["items"]["format"], "int64");
    Ok(())
}

#[test]
fn configuration_operations_document_permissions_and_distinct_receipts() {
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let paths = &document["paths"];
    let protected = serde_json::json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    let registration = &paths["/api/auth/registration-policy"]["get"];
    let site_info = &paths["/api/auth/site-info"]["get"];
    let features = &paths["/api/system/feature-policy"]["get"];
    assert_eq!(registration["operationId"], "auth_registration_policy");
    assert!(registration.get("security").is_none());
    assert_eq!(site_info["operationId"], "auth_site_info");
    assert!(site_info.get("security").is_none());
    assert_eq!(features["operationId"], "config_feature_policy");
    assert_eq!(features["security"], protected);
    for policy in [registration, site_info, features] {
        for status in ["200", "503"] {
            let header = &policy["responses"][status]["headers"]["Cache-Control"];
            assert_eq!(header["description"], "no-store");
        }
    }
    let get = &paths["/api/admin/system-configs"]["get"];
    let put = &paths["/api/admin/system-configs/{key}"]["put"];
    assert_eq!(get["security"], protected);
    assert_eq!(put["security"], protected);
    for status in ["400", "401", "403", "404", "409"] {
        assert!(put["responses"][status]["content"]["application/json"].is_object());
    }
    let schemas = &document["components"]["schemas"];
    let alternatives = schemas["ConfigUpdateResult"]["oneOf"].as_array().unwrap();
    assert_eq!(alternatives.len(), 2);
    assert!(
        alternatives.contains(&serde_json::json!({"$ref":"#/components/schemas/SystemConfigDto"}))
    );
    assert!(alternatives
        .contains(&serde_json::json!({"$ref":"#/components/schemas/ConfigWriteReceipt"})));
    assert_eq!(
        schemas["ConfigWriteReceipt"]["properties"]
            .as_object()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(schemas["ConfigWriteReceipt"]["additionalProperties"], false);
    assert_eq!(
        schemas["SystemConfigDto"]["properties"]["revision"]["type"],
        "string"
    );
    assert_eq!(
        schemas["UpdateSystemConfigRequest"]["properties"]["expected_revision"]["type"],
        "string"
    );
    for (name, count) in [("RegistrationPolicy", 3), ("FeaturePolicy", 4)] {
        let fields = schemas[name]["properties"].as_object().unwrap();
        assert_eq!(fields.len(), count);
        assert!(fields.values().all(|field| field["type"] == "boolean"));
    }
}

#[test]
fn submission_operations_declare_exact_security_alternatives() {
    let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let paths = &document["paths"];
    let protected = serde_json::json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    for path in [
        "/api/submissions",
        "/api/submissions/{id}",
        "/api/submissions/{id}/status",
    ] {
        assert_eq!(paths[path]["get"]["security"], protected, "GET {path}");
    }
    for path in ["/api/submissions", "/api/admin/rejudge"] {
        assert_eq!(paths[path]["post"]["security"], protected, "POST {path}");
    }
    assert!(paths.get("/api/submission/ping").is_none());
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(!schemas.contains_key("JudgeTaskMessage"));
    assert!(!schemas.contains_key("Value"));
}

#[test]
fn security_addon_creates_components_when_document_has_none() {
    let mut document = utoipa::openapi::OpenApiBuilder::new().build();
    SecurityAddon.modify(&mut document);
    let components = document.components.expect("security components");
    assert!(components.security_schemes.contains_key("bearer_auth"));
    assert!(components.security_schemes.contains_key("cookie_auth"));
}
