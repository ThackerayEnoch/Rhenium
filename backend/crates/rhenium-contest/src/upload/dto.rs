use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ContestImageDto {
    pub filename: String,
    pub url: String,
    pub content_type: String,
    pub size_bytes: u64,
}

#[derive(ToSchema)]
pub struct ContestImageUploadForm {
    #[schema(format = Binary)]
    pub file: String,
}
