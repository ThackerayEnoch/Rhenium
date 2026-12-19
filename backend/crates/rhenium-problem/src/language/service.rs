use rhenium_core::{AppResult, ErrorCode};
use rhenium_infra::{
    cache::{Block1CacheFamily, CacheClient},
    db::PgPool,
};

use super::dto::LanguageDto;

pub(super) async fn list(pool: PgPool, cache: CacheClient) -> AppResult<Vec<LanguageDto>> {
    cache
        .get_or_load_versioned(
            &pool,
            &[("languages_global", 0)],
            Block1CacheFamily::AllLanguages.tag_prefix(),
            600_000,
            (ErrorCode::ConfigNotFound, "语言目录不存在"),
            |conn| Box::pin(async move {
                let languages = sqlx::query_as::<_, LanguageDto>(
                    "SELECT id, name, description, starter_code, is_spj, sort_order FROM language WHERE is_enabled = TRUE ORDER BY sort_order ASC, id ASC",
                )
                .fetch_all(conn)
                .await
                .map_err(rhenium_core::AppError::internal)?;
                Ok(Some(languages))
            }),
        )
        .await
}
