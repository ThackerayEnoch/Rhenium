use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TestcaseDto {
    pub id: i64,
    pub problem_id: i64,
    pub input_file: String,
    pub output_file: String,
    pub sort_order: i32,
    pub is_enabled: bool,
    pub input_size_bytes: u64,
    pub output_size_bytes: u64,
    pub created_at: rhenium_core::UtcDateTime,
    pub updated_at: rhenium_core::UtcDateTime,
}

impl<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> for TestcaseDto {
    fn from_row(row: &'r sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        use sqlx::Row;

        Ok(Self {
            id: row.try_get("id")?,
            problem_id: row.try_get("problem_id")?,
            input_file: row.try_get("input_file")?,
            output_file: row.try_get("output_file")?,
            sort_order: row.try_get("sort_order")?,
            is_enabled: row.try_get("is_enabled")?,
            input_size_bytes: row
                .try_get::<i64, _>("input_size_bytes")
                .unwrap_or_default() as u64,
            output_size_bytes: row
                .try_get::<i64, _>("output_size_bytes")
                .unwrap_or_default() as u64,
            created_at: row
                .try_get::<rhenium_core::UtcDateTime, _>("created_at")
                .unwrap_or_else(|_| rhenium_core::UtcDateTime::now()),
            updated_at: row
                .try_get::<rhenium_core::UtcDateTime, _>("updated_at")
                .unwrap_or_else(|_| rhenium_core::UtcDateTime::now()),
        })
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TestcasePreviewDto {
    pub id: i64,
    pub input_content: String,
    pub output_content: String,
    pub input_size_bytes: u64,
    pub output_size_bytes: u64,
    pub input_truncated: bool,
    pub output_truncated: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TestcaseWrite {
    pub input_content: String,
    pub output_content: String,
    pub input_file: Option<String>,
    pub output_file: Option<String>,
    pub sort_order: i32,
    pub is_enabled: bool,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TestcaseUpdate {
    pub input_content: Option<String>,
    pub output_content: Option<String>,
    pub sort_order: Option<i32>,
    pub is_enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TestcaseReorderRequest {
    pub case_ids: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DownloadQuery {
    pub side: String,
}

#[derive(Debug, Clone, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UploadQuery {
    pub mode: String,
}

#[derive(utoipa::ToSchema)]
pub struct TestcaseZipUploadForm {
    #[schema(format = Binary)]
    pub file: String,
}

#[derive(utoipa::ToSchema)]
pub struct TestcaseReplaceFilesForm {
    #[schema(format = Binary)]
    pub input_file: Option<String>,
    #[schema(format = Binary)]
    pub output_file: Option<String>,
}
