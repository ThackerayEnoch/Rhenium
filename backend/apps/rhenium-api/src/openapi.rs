use crate::checker_compile;
use rhenium_auth::AuthSession;
use rhenium_contest::{
    announcement, clarification, contest, problem as contest_problem, rank,
    upload as contest_upload, ContestAccessMode, ContestPhase,
};
use rhenium_core::{CursorPageData, ErrorCode, JudgeStatus};
use rhenium_monitor::{errors, operation_logs, overview, stuck, system};
use rhenium_submission::{
    query as submission_query, rejudge, submit, RejudgeResponse, RejudgeScope, SubmissionCaseDto,
    SubmissionDetailDto, SubmissionListItemDto, SubmissionStatusDto, SubmitRequest, SubmitResponse,
};
use rhenium_user::{
    admin, auth, config, ip_policy, issue, notice, profile, rbac, security, shared, upload,
};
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
        auth::login,
        auth::register,
        auth::logout,
        profile::get_me,
        profile::update_me,
        profile::change_password,
        profile::first_password,
        profile::rank,
        profile::get_public_profile,
        admin::list_users,
        admin::create_user,
        admin::import_users,
        admin::update_user,
        rbac::list_roles,
        rbac::get_role_permissions,
        rbac::update_role_permissions,
        rbac::list_role_users,
        rbac::update_user_roles,
        rbac::list_permissions,
        security::list_online_users,
        security::kick_online_user,
        security::list_login_logs,
        security::login_log_stats,
        security::get_ip_strategy,
        security::update_ip_strategy,
        security::parse_ip_strategy_import,
        security::import_ip_strategies,
        rhenium_problem::problem::list_public,
        rhenium_problem::problem::get_public,
        rhenium_problem::problem::list_admin,
        rhenium_problem::problem::get_admin,
        rhenium_problem::problem::create,
        rhenium_problem::problem::update,
        checker_compile::compile_spj,
        checker_compile::compile_interactive,
        rhenium_problem::tag::list_public,
        rhenium_problem::tag::list_admin,
        rhenium_problem::tag::create,
        rhenium_problem::tag::update,
        rhenium_problem::tag::remove,
        rhenium_problem::language::list,
        rhenium_problem::testcase::list,
        rhenium_problem::testcase::preview,
        rhenium_problem::testcase::download,
        rhenium_problem::testcase::export,
        rhenium_problem::testcase::create,
        rhenium_problem::testcase::update,
        rhenium_problem::testcase::remove,
        rhenium_problem::testcase::upload_zip,
        rhenium_problem::testcase::replace_files,
        rhenium_problem::upload::upload,
        contest::hall,
        contest::overview,
        contest::join,
        contest::admin_list,
        contest::admin_detail,
        contest::create,
        contest::update,
        contest::resolve_users,
        contest::list_participants,
        contest::add_participants,
        contest::remove_participant,
        contest::replace_collaborators,
        contest_problem::lineup,
        contest_problem::contest_problem_detail,
        announcement::list_contest_announcements,
        announcement::create_contest_announcement,
        announcement::update_contest_announcement,
        announcement::delete_contest_announcement,
        clarification::reply_to_clarification,
        clarification::list_clarifications,
        clarification::create_clarification,
        clarification::clarification_detail,
        clarification::set_status,
        rank::rank,
        rank::statistics,
        contest_upload::upload,
        submission_query::list_submissions,
        submission_query::submission_detail,
        submission_query::submission_status,
        submit::create_submission,
        rejudge::rejudge_submissions,
        system::service::handler,
        overview::service::handler,
        stuck::service::handler,
        errors::service::list_handler,
        errors::service::detail_handler,
        errors::resolve::resolve_handler,
        errors::resolve::batch_resolve_handler,
        operation_logs::service::handler,
        notice::list_public,
        notice::get_public,
        notice::list_admin,
        notice::create,
        notice::update,
        notice::remove,
        issue::list,
        issue::detail,
        issue::create,
        issue::update,
        issue::remove,
        issue::comment,
        issue::remove_comment,
        config::list_public,
        config::list_admin,
        config::update,
        upload::serve,
        upload::issue_upload,
        upload::site_upload,
        upload::avatar,
    ),
    components(schemas(
        rhenium_core::JudgeCaseMode,
        ErrorCode,
        system::dto::SystemHealthDto,
        system::dto::PostgresHealthDto,
        system::dto::RedisHealthDto,
        system::dto::RabbitHealth,
        system::dto::QueueMetricsDto,
        system::dto::StorageHealthDto,
        system::dto::JudgerNodeHealthDto,
        system::dto::ApiHealthDto,
        system::dto::MetricsSnapshotDto,
        overview::dto::MonitorOverviewDto,
        overview::dto::OverviewSummary,
        overview::dto::VerdictCounts,
        overview::dto::LanguageSubmissionCountDto,
        overview::dto::HourlySubmissionTrendDto,
        overview::dto::ActiveContestDto,
        errors::dto::SystemErrorLogSummaryDto,
        errors::dto::SystemErrorLogDetailDto,
        errors::dto::ErrorLogListDto,
        errors::dto::ResolveErrorLogRequest,
        errors::dto::ResolveErrorLogBatchRequest,
        errors::dto::ResolveErrorLogBatchResponse,
        stuck::dto::StuckSubmissionDto,
        operation_logs::dto::OperationLogDto,

        AuthSession,
        auth::dto::LoginRequest,
        auth::dto::LoginUserDto,
        auth::dto::RegisterRequest,
        auth::dto::RegisteredUserDto,
        profile::dto::ChangePasswordRequest,
        profile::dto::FirstPasswordRequest,
        profile::dto::UpdateMyProfileRequest,
        profile::dto::CurrentUserDto,
        profile::dto::PublicUserProfileDto,
        profile::dto::UserRankItemDto,
        admin::dto::AdminUserDto,
        admin::dto::AdminUserListQuery,
        admin::dto::AdminCreateUserRequest,
        admin::dto::BatchImportUsersRequest,
        admin::dto::BatchImportUserItem,
        admin::dto::BatchImportedUserItemDto,
        admin::dto::BatchImportUsersResponse,
        admin::dto::AdminUpdateUserRequest,
        rbac::dto::RoleDto,
        rbac::dto::PermissionDto,
        rbac::dto::UpdateRolePermissionsRequest,
        rbac::dto::UpdateUserRolesRequest,
        rbac::dto::RoleMemberDto,
        security::dto::OnlineUserDto,
        security::dto::LoginLogQuery,
        security::dto::LoginLogDto,
        security::dto::LoginLogStatsDto,
        security::dto::IpStrategyDto,
        security::dto::UpsertUserIpStrategyRequest,
        security::dto::BatchIpStrategyImportRequest,
        security::dto::BatchIpStrategyImportItem,
        security::dto::BatchIpStrategyParsedItemDto,
        security::dto::BatchIpStrategyParseResponse,
        security::dto::BatchIpStrategyImportResponse,
        security::dto::OnlineUsersQuery,
        shared::UserProfileFields,
        shared::RoleBadgeDto,
        shared::UserStatsDto,
        shared::EmptyResponse,
        ip_policy::IpMode,
        ip_policy::IpScope,
        JudgeStatus,
        CursorPageData<SubmissionListItemDto>,
        SubmitRequest,
        SubmitResponse,
        SubmissionListItemDto,
        SubmissionCaseDto,
        SubmissionDetailDto,
        SubmissionStatusDto,
        RejudgeScope,
        RejudgeResponse,
        ContestAccessMode,
        ContestPhase,
        contest::AdminContestScope,
        contest::ContestListItemDto,
        contest::ContestLanguageDto,
        contest::ContestOverviewDto,
        contest::AdminContestDetailDto,
        contest::ContestLineupEntry,
        contest::SaveContestRequest,
        contest::CreateContestRequest,
        contest::ContestCreatedDto,
        contest::JoinContestRequest,
        contest::ContestUsersRequest,
        contest::ContestUserDto,
        contest::ResolveContestUsersRequest,
        contest::ResolveContestUsersDto,
        contest_problem::ContestProblemProgress,
        contest_problem::ContestProblemDto,
        contest_problem::ContestProblemExample,
        contest_problem::ContestProblemDetailDto,
        announcement::SaveContestAnnouncementRequest,
        announcement::ContestAnnouncementDto,
        clarification::CreateClarificationRequest,
        clarification::ReplyClarificationRequest,
        clarification::SetClarificationStatusRequest,
        clarification::ClarificationThreadDto,
        clarification::ClarificationMessageDto,
        clarification::ClarificationDetailDto,
        rank::RankProblemDto,
        rank::RankCellDto,
        rank::RankRowDto,
        rank::ContestRankDto,
        rank::ContestProblemStatisticsDto,
        rank::ContestStatisticsTotalsDto,
        rank::ContestStatisticsDto,
        contest_upload::ContestImageDto,
        contest_upload::ContestImageUploadForm,
        notice::dto::NoticeDto,
        notice::dto::CreateNoticeRequest,
        notice::dto::AdminNoticeQuery,
        notice::dto::UpdateNoticeRequest,
        issue::dto::IssueTagDto,
        issue::dto::IssueDto,
        issue::dto::CreateIssueRequest,
        issue::dto::UpdateIssueRequest,
        issue::dto::CreateCommentRequest,
        issue::dto::IssueListQuery,
        issue::dto::IssueCommentDto,
        issue::dto::IssueDetailDto,
        config::dto::SystemConfigDto,
        config::dto::UpdateSystemConfigRequest,
        config::dto::PublicSystemConfigResponse,
        upload::dto::UploadMediaDto,
        upload::dto::ImageUploadForm,
        rhenium_problem::language::LanguageDto,
        rhenium_problem::tag::TagDto,
        rhenium_problem::tag::AdminTagDto,
        rhenium_problem::tag::TagWrite,
        rhenium_problem::problem::ProblemExampleDto,
        rhenium_problem::problem::ProblemWrite,
        rhenium_problem::problem::ProblemListItemDto,
        rhenium_problem::problem::ProblemPageDto,
        rhenium_problem::problem::ProblemDetailDto,
        rhenium_problem::problem::AdminProblemDetailDto,
        checker_compile::CompileCheckerRequest,
        checker_compile::CompileCheckerResponse,
        rhenium_problem::testcase::TestcaseDto,
        rhenium_problem::testcase::TestcasePreviewDto,
        rhenium_problem::testcase::TestcaseWrite,
        rhenium_problem::testcase::TestcaseUpdate,
        rhenium_problem::testcase::TestcaseZipUploadForm,
        rhenium_problem::testcase::TestcaseReplaceFilesForm,
        rhenium_problem::upload::ProblemImageDto,
        rhenium_problem::upload::ProblemImageUploadForm,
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
        assert_eq!(operation_counts.values().sum::<usize>(), 110);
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
        ] {
            let operation = &document["paths"][path]["post"];
            assert_eq!(operation["operationId"], id, "POST {path}");
            assert_eq!(operation["security"], protected, "POST {path}");
            assert_eq!(operation_counts[id], 1, "checker operationId {id} collides");
        }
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
        for (path, method) in [
            ("/api/admin/tags", "get"),
            ("/api/admin/tags", "post"),
            ("/api/admin/tags/{id}", "put"),
            ("/api/admin/tags/{id}", "delete"),
            ("/api/admin/problems", "get"),
            ("/api/admin/problems", "post"),
            ("/api/admin/problems/{id}", "get"),
            ("/api/admin/problems/{id}", "put"),
            ("/api/admin/problems/{id}/testcases", "get"),
            ("/api/admin/problems/{id}/testcases", "post"),
            ("/api/admin/problems/{id}/testcases/{case_id}", "get"),
            ("/api/admin/problems/{id}/testcases/{case_id}", "put"),
            ("/api/admin/problems/{id}/testcases/{case_id}", "delete"),
            (
                "/api/admin/problems/{id}/testcases/{case_id}/download",
                "get",
            ),
            ("/api/admin/problems/{id}/testcases/export", "get"),
            ("/api/admin/problems/{id}/testcases/upload", "post"),
            ("/api/admin/problems/{id}/testcases/{case_id}/files", "put"),
            ("/api/admin/uploads/problem", "post"),
            ("/api/admin/monitor/system", "get"),
            ("/api/admin/monitor/overview", "get"),
            ("/api/admin/monitor/stuck-submissions", "get"),
            ("/api/admin/monitor/errors", "get"),
            ("/api/admin/monitor/errors/{id}", "get"),
            ("/api/admin/monitor/errors/{id}/resolve", "patch"),
            ("/api/admin/monitor/errors/resolve-batch", "post"),
            ("/api/admin/monitor/operation-logs", "get"),
            ("/api/users/me", "get"),
            ("/api/users/me", "put"),
            ("/api/users/me/password", "put"),
            ("/api/users/me/password/first", "put"),
            ("/api/admin/users", "get"),
            ("/api/admin/users", "post"),
            ("/api/admin/users/import", "post"),
            ("/api/admin/users/{id}", "put"),
            ("/api/admin/roles", "get"),
            ("/api/admin/roles/{id}/permissions", "get"),
            ("/api/admin/roles/{id}/permissions", "put"),
            ("/api/admin/roles/{id}/users", "get"),
            ("/api/admin/users/{id}/roles", "put"),
            ("/api/admin/permissions", "get"),
            ("/api/admin/online-users", "get"),
            ("/api/admin/online-users/{user_id}", "delete"),
            ("/api/admin/login-logs", "get"),
            ("/api/admin/login-logs/stats", "get"),
            ("/api/admin/users/{id}/ip-strategy", "get"),
            ("/api/admin/users/{id}/ip-strategy", "put"),
            ("/api/admin/ip-strategies/import/parse", "post"),
            ("/api/admin/ip-strategies/import", "post"),
        ] {
            let security = document["paths"][path][method]["security"]
                .as_array()
                .expect("protected security requirements");
            assert!(security
                .iter()
                .any(|entry| entry == &serde_json::json!({"bearer_auth": []})));
            assert!(security
                .iter()
                .any(|entry| entry == &serde_json::json!({"cookie_auth": []})));
        }
        for (path, method) in [
            ("/api/languages", "get"),
            ("/api/tags", "get"),
            ("/api/problems", "get"),
            ("/api/problems/{id}", "get"),
            ("/api/auth/login", "post"),
            ("/api/auth/register", "post"),
            ("/api/auth/logout", "post"),
            ("/api/users/rank", "get"),
            ("/api/users/{id}", "get"),
        ] {
            assert!(
                document["paths"][path][method].is_object(),
                "{method} {path}"
            );
            if path == "/api/problems" || path == "/api/problems/{id}" {
                assert!(document["paths"][path][method]["security"]
                    .as_array()
                    .is_some_and(|requirements| requirements
                        .iter()
                        .any(|entry| entry == &serde_json::json!({}))));
            } else {
                assert!(document["paths"][path][method].get("security").is_none());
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
        assert_eq!(document["paths"].as_object().unwrap().len(), 89);
        assert_eq!(operation_count, 110);
        assert!(document["paths"].get("/api/admin/monitor/ping").is_none());
    }

    #[test]
    fn submission_operations_declare_exact_security_alternatives() {
        let document = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let paths = &document["paths"];
        let optional = serde_json::json!([{}, {"bearer_auth": []}, {"cookie_auth": []}]);
        for path in [
            "/api/submissions",
            "/api/submissions/{id}",
            "/api/submissions/{id}/status",
        ] {
            assert_eq!(paths[path]["get"]["security"], optional, "GET {path}");
        }
        let protected = serde_json::json!([{"bearer_auth": []}, {"cookie_auth": []}]);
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
}
