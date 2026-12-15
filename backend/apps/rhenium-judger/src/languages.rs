use rhenium_core::{AppError, AppResult};
use rhenium_infra::config::JudgerConfig;
use serde::Deserialize;
use std::{collections::HashMap, fs, path::Path};

const EMBEDDED_LANGUAGES: &str = include_str!("../../../../config/languages.toml");
const REQUIRED: [&str; 7] = [
    "C++ 17", "C++ 20", "C 11", "Python 3", "Java 17", "Rust", "Go",
];
const DEFAULT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Language {
    pub name: String,
    pub is_spj: bool,
    pub src_name: String,
    pub exe_name: Option<String>,
    pub compile: Option<CompileProfile>,
    pub run: RunProfile,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileProfile {
    pub args: Vec<String>,
    pub env: Vec<String>,
    pub cpu_limit_ms: u64,
    pub clock_limit_ms: u64,
    pub memory_limit_mb: u64,
    pub proc_limit: u64,
    pub output_limit_bytes: usize,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunProfile {
    pub args: Vec<String>,
    pub env: Vec<String>,
    pub time_multiplier: f64,
    pub time_extra_ms: u64,
    pub memory_multiplier: f64,
    pub memory_extra_mb: u64,
    pub proc_limit: u64,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LanguageFile {
    languages: Vec<Language>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveLimits {
    pub time_ms: u64,
    pub clock_ms: u64,
    pub memory_bytes: u64,
    pub stack_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct LanguagesRegistry {
    languages: HashMap<String, Language>,
}

impl LanguagesRegistry {
    pub fn load(config: &JudgerConfig) -> AppResult<Self> {
        let source = config
            .languages_config
            .as_deref()
            .map(read_config)
            .transpose()?
            .unwrap_or_else(|| EMBEDDED_LANGUAGES.to_owned());
        let parsed: LanguageFile = toml::from_str(&source).map_err(AppError::internal)?;
        if parsed.languages.len() != REQUIRED.len() {
            return Err(AppError::internal(
                "language configuration must define exactly seven supported languages",
            ));
        }
        let languages: HashMap<_, _> = parsed
            .languages
            .into_iter()
            .map(|language| (language.name.clone(), language))
            .collect();
        if languages.len() != REQUIRED.len()
            || REQUIRED.iter().any(|name| !languages.contains_key(*name))
        {
            return Err(AppError::internal(
                "language configuration must define all seven supported languages",
            ));
        }
        for language in languages.values() {
            validate(language)?;
        }
        Ok(Self { languages })
    }
    pub fn get(&self, name: &str) -> Option<&Language> {
        self.languages.get(name)
    }
    pub fn all(&self) -> impl Iterator<Item = &Language> {
        self.languages.values()
    }
}

fn read_config(path: &Path) -> AppResult<String> {
    fs::read_to_string(path).map_err(AppError::internal)
}

fn validate(language: &Language) -> AppResult<()> {
    if language.name.trim().is_empty()
        || language.src_name.is_empty()
        || language.run.args.is_empty()
        || !language.run.time_multiplier.is_finite()
        || language.run.time_multiplier < 1.0
        || !language.run.memory_multiplier.is_finite()
        || language.run.memory_multiplier < 1.0
        || language.run.proc_limit == 0
        || language
            .compile
            .as_ref()
            .is_some_and(|profile| profile.args.is_empty() || profile.proc_limit == 0)
    {
        return Err(AppError::internal("invalid language profile"));
    }
    Ok(())
}

impl Language {
    pub fn effective_limits(&self, time_ms: u64, memory_mb: u64, stack_mb: u64) -> EffectiveLimits {
        let time =
            ((time_ms as f64) * self.run.time_multiplier).ceil() as u64 + self.run.time_extra_ms;
        let memory = ((memory_mb as f64) * self.run.memory_multiplier).ceil() as u64
            + self.run.memory_extra_mb;
        let memory_bytes = memory.saturating_mul(1024 * 1024);
        EffectiveLimits {
            time_ms: time,
            clock_ms: time.saturating_mul(2).max(time.saturating_add(1000)),
            memory_bytes,
            stack_bytes: (stack_mb.saturating_mul(1024 * 1024)).min(memory_bytes),
        }
    }
    pub fn run_args(&self, memory_mb: u64) -> Vec<String> {
        self.run
            .args
            .iter()
            .map(|arg| arg.replace("{memory_mb}", &memory_mb.to_string()))
            .collect()
    }
    pub fn compile_env(&self) -> Vec<String> {
        with_path(
            self.compile
                .as_ref()
                .map_or(&[][..], |profile| profile.env.as_slice()),
        )
    }
    pub fn run_env(&self) -> Vec<String> {
        with_path(&self.run.env)
    }
}

pub fn with_path(configured: &[String]) -> Vec<String> {
    let mut env = configured.to_vec();
    if !env.iter().any(|entry| entry.starts_with("PATH=")) {
        env.push(format!("PATH={DEFAULT_PATH}"));
    }
    env
}
