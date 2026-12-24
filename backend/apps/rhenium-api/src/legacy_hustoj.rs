use rhenium_core::{AppError, AppResult};
use rhenium_infra::config::HttpConfig;
use rhenium_user::legacy_hustoj::{LegacyHustoj, LegacyUserSource, MySqlLegacyUserSource};
use std::{env, path::PathBuf, sync::Arc};

pub(super) fn load(http: &HttpConfig) -> AppResult<LegacyHustoj> {
    let directory = env::var_os("HUSTOJ_SESSION_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let max_age = value("HUSTOJ_SESSION_MAX_AGE_SECS")?
        .map(|value| value.parse())
        .transpose()
        .map_err(|_| AppError::internal("invalid HUSTOJ_SESSION_MAX_AGE_SECS"))?
        .unwrap_or(1440);
    let mysql = value("HUSTOJ_LEGACY_MYSQL_URL")?
        .as_deref()
        .map(MySqlLegacyUserSource::connect_lazy)
        .transpose()?
        .map(|source| Arc::new(source) as Arc<dyn LegacyUserSource>);
    LegacyHustoj::new(directory, max_age, mysql, http.clone())
}

fn value(key: &str) -> AppResult<Option<String>> {
    match env::var(key) {
        Ok(value) => Ok((!value.trim().is_empty()).then_some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(AppError::internal(format!("invalid {key}"))),
    }
}
