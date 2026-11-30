use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    pub bind_addr: String,
    pub redis_url: String,
    pub database_url: String,
    pub amqp_url: String,
    pub judger_internal_url: String,
    pub go_judge_url: String,
    pub go_judge_token: String,
}
