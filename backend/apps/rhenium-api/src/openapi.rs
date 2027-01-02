use crate::checker_compile;
use rhenium_auth::AuthSession;
use rhenium_contest::{
    announcement, clarification, contest, problem as contest_problem, rank,
    upload as contest_upload, ContestAccessMode, ContestPhase,
};
use rhenium_core::{CursorPageData, ErrorCode, JudgeStatus, ProblemUserStatus};
use rhenium_monitor::{errors, operation_logs, overview, stuck, system};
use rhenium_submission::{
    query as submission_query, rejudge, submit, RejudgeResponse, RejudgeScope, SubmissionCaseDto,
    SubmissionDetailDto, SubmissionListItemDto, SubmissionStatusDto, SubmitRequest, SubmitResponse,
};
use rhenium_user::{
    admin, auth, config, ip_policy, issue, legacy_hustoj, notice, profile, rbac, security, shared,
    upload,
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
        auth::keepalive,
        legacy_hustoj::login_legacy,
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
        admin::check_import_users,
        admin::get_default_password,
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
        security::list_ip_strategies,
        security::get_ip_strategy,
        security::update_ip_strategy,
        security::parse_ip_strategy_import,
        security::import_ip_strategies,
        rhenium_problem::problem::list_public,
        rhenium_problem::problem::get_public,
        rhenium_problem::problem::problem_statistics,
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
        rhenium_problem::testcase::reorder,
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
        contest::remove_participants,
        contest::remove_participant,
        contest::replace_collaborators,
        contest_problem::lineup,
        contest_problem::contest_problem_detail,
        contest_problem::contest_problem_statistics,
        announcement::list_contest_announcements,
        announcement::create_contest_announcement,
        announcement::update_contest_announcement,
        announcement::delete_contest_announcement,
        clarification::reply_to_clarification,
        clarification::list_clarifications,
        clarification::create_clarification,
        clarification::clarification_detail,
        clarification::upload_image,
        clarification::set_status,
        rank::rank,
        rank::statistics,
        rank::student_statistics,
        rank::export::export_submissions,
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
        config::registration_policy,
        config::site_info,
        config::feature_policy,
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
        admin::dto::AdminDefaultPasswordDto,
        admin::dto::AdminUserListQuery,
        admin::dto::AdminCreateUserRequest,
        admin::dto::BatchImportUsersRequest,
        admin::dto::BatchImportUserItem,
        admin::dto::BatchImportedUserItemDto,
        admin::dto::BatchImportUsersResponse,
        admin::dto::BatchImportConflictCheckRequest,
        admin::dto::BatchImportConflictCheckItem,
        admin::dto::BatchImportConflictCheckResponse,
        admin::dto::AdminUpdateUserRequest,
        admin::dto::ResetPasswordMode,
        rbac::dto::RoleDto,
        rbac::dto::PermissionDto,
        rbac::dto::UpdateRolePermissionsRequest,
        rbac::dto::UpdateUserRolesRequest,
        rbac::dto::RoleMemberDto,
        security::dto::OnlineUserDto,
        security::dto::OnlineUsersPageDto,
        security::dto::LoginLogQuery,
        security::dto::LoginLogDto,
        security::dto::LoginLogStatsDto,
        security::dto::IpStrategyDto,
        security::dto::IpStrategyListItemDto,
        security::dto::IpStrategyStatus,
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
        ProblemUserStatus,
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
        contest_problem::ContestProblemStatisticsItemDto,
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
        rank::ContestTrendBucketDto,
        rank::ContestStudentStatisticsDto,
        rank::ContestStudentStatisticsPageDto,
        rank::ContestSubmissionExportScope,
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
        config::dto::ConfigWriteReceipt,
        config::dto::ConfigUpdateResult,
        config::dto::RegistrationPolicy,
        config::dto::SitePublicInfo,
        config::dto::FeaturePolicy,
        config::dto::SiteBasic,
        config::dto::HomeBanners,
        config::dto::Banner,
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
        rhenium_problem::problem::AdminProblemListItemDto,
        rhenium_problem::problem::AdminProblemPageDto,
        rhenium_problem::problem::ProblemDetailDto,
        rhenium_problem::problem::ProblemStatisticsDto,
        rhenium_problem::problem::AdminProblemDetailDto,
        checker_compile::CompileCheckerRequest,
        checker_compile::CompileCheckerResponse,
        rhenium_problem::testcase::TestcaseDto,
        rhenium_problem::testcase::TestcasePreviewDto,
        rhenium_problem::testcase::TestcaseWrite,
        rhenium_problem::testcase::TestcaseUpdate,
        rhenium_problem::testcase::TestcaseReorderRequest,
        rhenium_problem::testcase::TestcaseZipUploadForm,
        rhenium_problem::testcase::TestcaseReplaceFilesForm,
        rhenium_problem::upload::ProblemImageDto,
        rhenium_problem::upload::ProblemImageUploadForm,
    )),
    modifiers(&SecurityAddon)
)]
pub struct ApiDoc;

#[cfg(test)]
#[path = "openapi/tests.rs"]
mod tests;

#[cfg(test)]
#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL and a private Redis Unix socket"]
async fn contest_roster_handlers_preserve_cache_on_rollback_and_support_single_remove(
    pool: sqlx::PgPool,
) -> Result<(), Box<dyn std::error::Error>> {
    use axum::{
        extract::{Path, State},
        Extension, Json,
    };
    use rhenium_auth::{perm, CurrentUser};
    use rhenium_core::{AppError, ContestId, RequestContext, UserId};
    use rhenium_infra::cache::{CacheClient, RedisKey};

    let socket = std::env::var("RHENIUM_ROSTER_TEST_REDIS_SOCKET")?;
    let client = redis::Client::open(format!("redis+unix://{socket}"))?;
    let cache = CacheClient::new(redis::aio::ConnectionManager::new(client).await?);
    sqlx::raw_sql(
        "INSERT INTO user_account (id, username, nickname, password_hash)
         VALUES (1, 'owner', 'Owner', 'fixture'), (2, 'batch', 'Batch', 'fixture'),
                (3, 'legacy', 'Legacy', 'fixture');
         INSERT INTO role (name, code) VALUES ('Fixture owner', 'sysadmin') ON CONFLICT (code) DO NOTHING;
         INSERT INTO user_role (user_id, role_id) SELECT 1, id FROM role WHERE code = 'sysadmin';
         INSERT INTO contest (id, creator_id, title, start_time, end_time)
         VALUES (10, 1, 'Fixture', NOW(), NOW() + INTERVAL '1 hour');
         INSERT INTO contest_user (contest_id, user_id) VALUES (10, 2), (10, 3);
         ALTER TABLE operation_log ADD CONSTRAINT reject_roster_audit CHECK (summary <> '批量移除竞赛选手');",
    )
    .execute(&pool)
    .await?;
    let contest = ContestId::new(10).ok_or("invalid contest fixture ID")?;
    let batch_user = UserId::new(2).ok_or("invalid participant fixture ID")?;
    let legacy_user = UserId::new(3).ok_or("invalid participant fixture ID")?;
    let actor = AuthSession {
        user_id: UserId::new(1).ok_or("invalid owner fixture ID")?,
        username: "owner".to_owned(),
        roles: vec![rhenium_auth::role::SYSADMIN.to_owned()],
        perms: vec![perm::CONTEST_UPDATE.to_owned()],
        login_ip: None,
        login_at: None,
    };
    let context = RequestContext {
        trace_id: "roster-handler-test".to_owned(),
        client_ip: None,
    };
    let remove_batch = || {
        contest::remove_participants(
            State(pool.clone()),
            State(cache.clone()),
            CurrentUser(actor.clone()),
            Path(contest),
            Extension(context.clone()),
            Json(contest::ContestUsersRequest {
                user_ids: vec![batch_user],
            }),
        )
    };
    let rank_key = || RedisKey::ContestRank(contest);
    let roster = || {
        sqlx::query_scalar::<_, UserId>(
            "SELECT user_id FROM contest_user WHERE contest_id = $1 ORDER BY user_id",
        )
        .bind(contest)
        .fetch_all(&pool)
    };

    cache.set_json(rank_key(), &17).await?;
    let result = remove_batch().await;
    assert!(
        matches!(result, Err(AppError::Internal(detail)) if detail.contains("reject_roster_audit"))
    );
    assert_eq!(roster().await?, vec![batch_user, legacy_user]);
    assert_eq!(cache.get_json::<u32>(rank_key()).await, Some(17));

    sqlx::query("ALTER TABLE operation_log DROP CONSTRAINT reject_roster_audit")
        .execute(&pool)
        .await?;
    remove_batch().await?;
    assert_eq!(roster().await?, vec![legacy_user]);
    assert_eq!(cache.get_json::<u32>(rank_key()).await, None);

    cache.set_json(rank_key(), &17).await?;
    contest::remove_participant(
        State(pool.clone()),
        State(cache.clone()),
        CurrentUser(actor),
        Path((contest, legacy_user)),
        Extension(context),
    )
    .await?;
    assert!(roster().await?.is_empty());
    assert_eq!(cache.get_json::<u32>(rank_key()).await, None);
    Ok(())
}
