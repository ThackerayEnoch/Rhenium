use serde::{Deserialize, Serialize};

pub type MqConnection = lapin::Connection;

pub mod topology {
    pub const JUDGE_TASK_EXCHANGE: &str = "JudgeTaskExchange";
    pub const JUDGE_TASK_QUEUE: &str = "JudgeTaskQueue";
    pub const JUDGE_TASK_ROUTING_KEY: &str = "JudgeTaskRouting";

    pub const REMOTE_JUDGE_TASK_EXCHANGE: &str = "RemoteJudgeTaskExchange";
    pub const REMOTE_JUDGE_TASK_QUEUE: &str = "RemoteJudgeTaskQueue";
    pub const REMOTE_JUDGE_TASK_ROUTING_KEY: &str = "RemoteJudgeTaskRouting";

    pub const JUDGE_DLX_EXCHANGE: &str = "JudgeDlxExchange";
    pub const JUDGE_DLQ: &str = "JudgeDeadLetterQueue";
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MqConfig {
    pub amqp_url: String,
    pub consumer_prefetch: u16,
}
