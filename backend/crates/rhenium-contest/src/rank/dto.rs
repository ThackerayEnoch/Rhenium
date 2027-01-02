use rhenium_core::{PageData, ProblemId, SubmissionId, UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::IntoParams;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ContestSubmissionExportScope {
    Ac,
    All,
}

impl ContestSubmissionExportScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ac => "ac",
            Self::All => "all",
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct ContestSubmissionExportQuery {
    pub scope: ContestSubmissionExportScope,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct RankProblemDto {
    pub problem_id: ProblemId,
    pub display_seq: i32,
    pub title: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct RankCellDto {
    pub is_solved: bool,
    pub wrong_tries: i64,
    pub solved_submission_id: Option<SubmissionId>,
    pub solved_time_mins: Option<i64>,
    pub is_first_blood: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RankRowDto {
    pub user_id: UserId,
    pub username: String,
    pub nickname: String,
    pub solved_count: usize,
    pub total_penalty_mins: i64,
    pub last_ac_at: Option<UtcDateTime>,
    pub problems: Vec<RankCellDto>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestRankDto {
    pub server_time: UtcDateTime,
    pub cached_at: UtcDateTime,
    pub cache_expires_at: UtcDateTime,
    pub problems: Vec<RankProblemDto>,
    pub rows: Vec<RankRowDto>,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ContestProblemStatisticsDto {
    pub problem_id: ProblemId,
    pub display_seq: i32,
    pub title: String,
    pub submission_count: i64,
    pub ac_count: i64,
    pub wa_count: i64,
    pub tle_count: i64,
    pub mle_count: i64,
    pub re_count: i64,
    pub ce_count: i64,
    pub other_count: i64,
    pub distinct_submitters: i64,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ContestStatisticsTotalsDto {
    pub registered_count: i64,
    pub active_submitter_count: i64,
    pub total_submissions: i64,
    pub total_ac: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestStatisticsDto {
    #[serde(flatten)]
    pub totals: ContestStatisticsTotalsDto,
    pub problems: Vec<ContestProblemStatisticsDto>,
    pub trend: Option<Vec<ContestTrendBucketDto>>,
    #[schema(required = false)]
    pub can_view_student_statistics: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestTrendBucketDto {
    pub start_at: UtcDateTime,
    /// Exclusive except for the final bucket, which includes the contest end.
    pub end_at: UtcDateTime,
    pub submission_count: i64,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ContestStudentStatisticsDto {
    pub user_id: UserId,
    pub username: Option<String>,
    pub nickname: Option<String>,
    pub solved_count: i64,
    pub submission_count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestStudentStatisticsPageDto {
    #[serde(flatten)]
    pub page: PageData<ContestStudentStatisticsDto>,
    pub problem_count: i64,
}
