use rhenium_core::AppResult;
use rhenium_infra::{
    cache::{CacheClient, RedisKey},
    db::PgPool,
};

use super::dto::LanguageDto;

pub(super) async fn list(pool: PgPool, cache: CacheClient) -> AppResult<Vec<LanguageDto>> {
    cache
        .get_or_load(RedisKey::AllLanguages, || async {
            sqlx::query_as::<_, LanguageDto>(
                "SELECT id, name, description, starter_code, is_spj, sort_order FROM language WHERE is_enabled = TRUE ORDER BY sort_order ASC, id ASC",
            )
            .fetch_all(&pool)
            .await
            .map_err(rhenium_core::AppError::internal)
        })
        .await
}
