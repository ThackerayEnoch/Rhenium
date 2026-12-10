use serde::Serialize;
use utoipa::ToSchema;
#[derive(Debug, Serialize, ToSchema)]
pub struct UploadMediaDto {
    pub url: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: usize,
}
#[derive(ToSchema)]
pub struct ImageUploadForm {
    #[schema(value_type=String,format=Binary)]
    pub file: Vec<u8>,
}
