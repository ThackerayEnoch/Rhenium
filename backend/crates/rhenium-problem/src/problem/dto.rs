use rhenium_core::{JudgeStatus, ProblemUserStatus, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProblemExampleDto {
    pub input: String,
    pub output: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ProblemWrite {
    pub display_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub input_desc: Option<String>,
    pub output_desc: Option<String>,
    pub examples: Vec<ProblemExampleDto>,
    pub hint: Option<String>,
    pub visibility: i16,
    pub judge_mode: String,
    #[serde(default)]
    pub judge_case_mode: rhenium_core::JudgeCaseMode,
    pub spj_code: Option<String>,
    pub spj_language: Option<String>,
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub stack_limit_mb: i32,
    pub remove_end_blank: bool,
    pub code_share: bool,
    pub open_case_result: bool,
    pub language_ids: Vec<i64>,
    pub tag_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProblemListItemDto {
    pub id: i64,
    pub display_id: Option<String>,
    pub title: String,
    pub visibility: i16,
    pub judge_mode: String,
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub judge_version: i64,
    pub submission_count: i32,
    pub ac_count: i32,
    pub is_solved: bool,
    pub user_status: Option<ProblemUserStatus>,
    pub wa_count: i32,
    pub tle_count: i32,
    pub mle_count: i32,
    pub re_count: i32,
    pub ce_count: i32,
    pub tags: Vec<super::super::tag::TagDto>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub(super) struct ProblemListRow {
    pub id: i64,
    pub display_id: Option<String>,
    pub title: String,
    pub visibility: i16,
    pub judge_mode: String,
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub judge_version: i64,
    pub submission_count: i32,
    pub ac_count: i32,
    pub is_solved: bool,
    pub latest_status: Option<i16>,
    pub wa_count: i32,
    pub tle_count: i32,
    pub mle_count: i32,
    pub re_count: i32,
    pub ce_count: i32,
}

impl From<ProblemListRow> for ProblemListItemDto {
    fn from(row: ProblemListRow) -> Self {
        Self {
            id: row.id,
            display_id: row.display_id,
            title: row.title,
            visibility: row.visibility,
            judge_mode: row.judge_mode,
            time_limit_ms: row.time_limit_ms,
            memory_limit_mb: row.memory_limit_mb,
            judge_version: row.judge_version,
            submission_count: row.submission_count,
            ac_count: row.ac_count,
            is_solved: row.is_solved,
            user_status: if row.is_solved {
                Some(ProblemUserStatus::Ac)
            } else {
                row.latest_status.map(|status| {
                    JudgeStatus::from_i16(status).map_or(
                        ProblemUserStatus::Re,
                        ProblemUserStatus::from_problem_submission,
                    )
                })
            },
            wa_count: row.wa_count,
            tle_count: row.tle_count,
            mle_count: row.mle_count,
            re_count: row.re_count,
            ce_count: row.ce_count,
            tags: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProblemPageDto {
    pub items: Vec<ProblemListItemDto>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminProblemListItemDto {
    #[serde(flatten)]
    pub problem: ProblemListItemDto,
    pub created_by_nickname: Option<String>,
    /// Nickname of the last core configuration editor.
    pub updated_by_nickname: Option<String>,
    pub created_at: UtcDateTime,
    /// Last update to the problem row, including testcase maintenance.
    pub updated_at: UtcDateTime,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminProblemPageDto {
    pub items: Vec<AdminProblemListItemDto>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProblemDetailDto {
    pub id: i64,
    pub display_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub input_desc: Option<String>,
    pub output_desc: Option<String>,
    pub examples: Vec<ProblemExampleDto>,
    pub hint: Option<String>,
    pub visibility: i16,
    pub judge_mode: String,
    pub creator_username: Option<String>,
    pub creator_nickname: Option<String>,
    pub judge_case_mode: rhenium_core::JudgeCaseMode,
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub stack_limit_mb: i32,
    pub remove_end_blank: bool,
    pub code_share: bool,
    pub open_case_result: bool,
    pub judge_version: i64,
    pub submission_count: i32,
    pub ac_count: i32,
    pub is_solved: bool,
    pub wa_count: i32,
    pub tle_count: i32,
    pub mle_count: i32,
    pub re_count: i32,
    pub ce_count: i32,
    pub languages: Vec<super::super::language::LanguageDto>,
    pub tags: Vec<super::super::tag::TagDto>,
}

#[derive(Debug, Clone, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ProblemListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub visibility: Option<i16>,
    pub tag_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminProblemListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub visibility: Option<i16>,
    pub tag_id: Option<i64>,
    pub judge_mode: Option<String>,
    pub created_by: Option<rhenium_core::UserId>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminProblemDetailDto {
    #[serde(flatten)]
    pub problem: ProblemDetailDto,
    pub spj_code: Option<String>,
    pub spj_language: Option<String>,
    pub created_by: rhenium_core::UserId,
    pub updated_by: rhenium_core::UserId,
    pub language_ids: Vec<i64>,
    pub testcase_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct ProblemStatisticsDto {
    pub problem_id: rhenium_core::ProblemId,
    pub submission_count: i32,
    pub ac_count: i32,
    pub wa_count: i32,
    pub tle_count: i32,
    pub mle_count: i32,
    pub re_count: i32,
    pub ce_count: i32,
}
