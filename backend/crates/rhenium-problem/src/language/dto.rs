use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, ToSchema)]
pub struct LanguageDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub starter_code: Option<String>,
    pub is_spj: bool,
    pub sort_order: i32,
}
