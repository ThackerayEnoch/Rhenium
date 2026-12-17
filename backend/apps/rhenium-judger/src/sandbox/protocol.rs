use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RunRequest {
    pub cmd: Vec<Cmd>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub pipe_mapping: Vec<PipeMap>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Cmd {
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub env: Vec<String>,
    #[serde(default)]
    pub files: Vec<Option<File>>,
    #[serde(skip_serializing_if = "HashMap::is_empty", default)]
    pub copy_in: HashMap<String, File>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub copy_out: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub copy_out_cached: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub cpu_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub clock_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub memory_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub stack_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub proc_limit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub copy_out_max: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum File {
    Memory {
        content: String,
    },
    Prepared {
        #[serde(rename = "fileId")]
        file_id: String,
    },
    Collector {
        name: String,
        max: i64,
    },
}

impl File {
    pub fn inline(_name: impl Into<String>, content: impl Into<String>) -> Self {
        Self::Memory {
            content: content.into(),
        }
    }
    pub fn remote(id: impl Into<String>) -> Self {
        Self::Prepared { file_id: id.into() }
    }
    pub fn collector(name: impl Into<String>, max: i64) -> Self {
        Self::Collector {
            name: name.into(),
            max,
        }
    }
    pub fn file_id(&self) -> Option<&str> {
        match self {
            Self::Prepared { file_id } => Some(file_id),
            _ => None,
        }
    }
    pub fn replace_file_id(&mut self, id: String) {
        if matches!(self, Self::Prepared { .. }) {
            *self = Self::Prepared { file_id: id };
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipeMap {
    #[serde(rename = "in")]
    pub in_: PipeIndex,
    pub out: PipeIndex,
    pub name: String,
    pub max: u64,
    pub proxy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipeIndex {
    pub index: usize,
    pub fd: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub status: String,
    #[serde(default)]
    pub exit_status: i32,
    #[serde(default)]
    pub time: u64,
    #[serde(default)]
    pub memory: u64,
    #[serde(default)]
    pub files: HashMap<String, String>,
    #[serde(default)]
    pub file_ids: HashMap<String, String>,
    #[serde(default)]
    pub file_error: Vec<FileError>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct FileError {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxStatus {
    Accepted,
    TimeLimit,
    MemoryLimit,
    OutputLimit,
    Signalled,
    Nonzero,
    Internal,
    File,
    Unknown,
}

impl SandboxStatus {
    pub fn parse(raw: &str) -> Self {
        match raw.to_ascii_lowercase().as_str() {
            "accepted" => Self::Accepted,
            "time limit exceeded" | "tle" => Self::TimeLimit,
            "memory limit exceeded" | "mle" => Self::MemoryLimit,
            "output limit exceeded" | "ole" => Self::OutputLimit,
            "signalled" => Self::Signalled,
            "nonzero exit status" | "non zero exit status" => Self::Nonzero,
            "internal error" => Self::Internal,
            "file error" => Self::File,
            _ => Self::Unknown,
        }
    }
}
