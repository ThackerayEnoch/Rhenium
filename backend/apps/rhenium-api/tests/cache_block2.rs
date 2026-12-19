use reqwest::{header, Client, StatusCode};
use rhenium_infra::mq::MqClient;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, AssertSqlSafe, PgPool};
use std::{
    env,
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(45);
const ADMIN_USERNAME: &str = "e2e_sysadmin";
const ADMIN_PASSWORD: &str = "E2e-bootstrap-Password-42!";

// Reuse the disposable PostgreSQL database, Redis process and RabbitMQ vhost.
#[allow(dead_code)]
#[path = "cache_block1/support.rs"]
mod isolated;
#[path = "cache_block2/support.rs"]
mod support;
use support::{
    ensure_success, env_or_default, is_healthy, reap_child, replace_database, repo_path,
    urlencoding_path,
};

#[path = "cache_block2/baseline_parity.rs"]
mod baseline_parity;
#[path = "cache_block2/baseline_parity_staff.rs"]
mod baseline_parity_staff;
#[path = "cache_block2/boundaries.rs"]
mod boundaries;
#[path = "cache_block2/concurrency.rs"]
mod concurrency;
#[path = "cache_block2/drift_drills.rs"]
mod drift_drills;
#[path = "cache_block2/parity.rs"]
mod parity;
#[path = "cache_block2/parity_extra.rs"]
mod parity_extra;
#[path = "cache_block2/tx_revoke_drill.rs"]
mod tx_revoke_drill;
