use rhenium_auth::AuthSession;
use rhenium_contest::ContestSummaryDto;
use rhenium_core::ErrorCode;
use rhenium_problem::ProblemSummaryDto;
use rhenium_submission::JudgeTaskMessage;
use rhenium_user::UserProfileDto;
use utoipa::OpenApi;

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
    components(
        schemas(
            ErrorCode,
            AuthSession,
            UserProfileDto,
            ProblemSummaryDto,
            ContestSummaryDto,
            JudgeTaskMessage,
        )
    )
)]
pub struct ApiDoc;
