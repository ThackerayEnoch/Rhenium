use serde::{Deserialize, Serialize};

pub type PgPool = sqlx::PgPool;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PgConfig {
    pub database_url: String,
    pub max_connections: u32,
}
