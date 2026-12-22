use rhenium_core::{AppError, AppResult};
use rhenium_infra::config::JudgerConfig;
use serde::Deserialize;
use std::{collections::HashMap, fs, path::Path};

const EMBEDDED_LANGUAGES: &str = include_str!("../../../../config/languages.toml");
const REQUIRED: [&str; 12] = [
    "C++ 11",
    "C++ 11 With O2",
    "C++ 17",
    "C++ 17 With O2",
    "C++ 20",
    "C++ 20 With O2",
    "C 11",
    "C 11 With O2",
    "Python 3",
    "Java 17",
    "Rust",
    "Go",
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
                "language configuration must define exactly twelve supported languages",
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
                "language configuration must define all twelve supported languages",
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
    if language.name.trim().is_empty() {
        return Err(profile_error(language, "name"));
    }
    if language.src_name.is_empty() {
        return Err(profile_error(language, "src_name"));
    }
    match (&language.compile, &language.exe_name) {
        (Some(_), Some(name)) if !name.trim().is_empty() => {}
        (None, None) => {}
        _ => return Err(profile_error(language, "exe_name")),
    }
    if language.run.args.is_empty() {
        return Err(profile_error(language, "run.args"));
    }
    if !(1.0..=10.0).contains(&language.run.time_multiplier)
        || !language.run.time_multiplier.is_finite()
    {
        return Err(profile_error(language, "run.time_multiplier"));
    }
    if !(1.0..=10.0).contains(&language.run.memory_multiplier)
        || !language.run.memory_multiplier.is_finite()
    {
        return Err(profile_error(language, "run.memory_multiplier"));
    }
    if language.run.time_extra_ms > 60_000 {
        return Err(profile_error(language, "run.time_extra_ms"));
    }
    if language.run.memory_extra_mb > 4096 {
        return Err(profile_error(language, "run.memory_extra_mb"));
    }
    if language.run.proc_limit == 0 {
        return Err(profile_error(language, "run.proc_limit"));
    }
    let effective_time = checked_profile_limit(
        60_000,
        language.run.time_multiplier,
        language.run.time_extra_ms,
    )
    .ok_or_else(|| profile_error(language, "run effective time"))?;
    checked_profile_limit(
        4096,
        language.run.memory_multiplier,
        language.run.memory_extra_mb,
    )
    .and_then(|value| value.checked_mul(1024 * 1024))
    .ok_or_else(|| profile_error(language, "run effective memory"))?;
    effective_time
        .checked_mul(2)
        .filter(|clock| *clock <= u64::MAX / 1_000_000)
        .ok_or_else(|| profile_error(language, "run effective clock_limit_ms"))?;
    if let Some(profile) = &language.compile {
        if profile.args.is_empty() {
            return Err(profile_error(language, "compile.args"));
        }
        for (field, value) in [
            ("compile.cpu_limit_ms", profile.cpu_limit_ms),
            ("compile.clock_limit_ms", profile.clock_limit_ms),
            ("compile.memory_limit_mb", profile.memory_limit_mb),
            ("compile.proc_limit", profile.proc_limit),
            (
                "compile.output_limit_bytes",
                profile.output_limit_bytes as u64,
            ),
        ] {
            if value == 0 {
                return Err(profile_error(language, field));
            }
        }
        if profile.output_limit_bytes > i64::MAX as usize {
            return Err(profile_error(language, "compile.output_limit_bytes"));
        }
        for (field, value, multiplier) in [
            ("compile.cpu_limit_ms", profile.cpu_limit_ms, 1_000_000),
            ("compile.clock_limit_ms", profile.clock_limit_ms, 1_000_000),
            (
                "compile.memory_limit_mb",
                profile.memory_limit_mb,
                1024 * 1024,
            ),
        ] {
            if value > u64::MAX / multiplier {
                return Err(profile_error(language, field));
            }
        }
        if profile.clock_limit_ms < profile.cpu_limit_ms {
            return Err(profile_error(language, "compile.clock_limit_ms"));
        }
    }
    Ok(())
}

fn profile_error(language: &Language, field: &str) -> AppError {
    AppError::internal(format!(
        "invalid language profile {} field {field}",
        language.name
    ))
}

fn checked_profile_limit(base: u64, multiplier: f64, extra: u64) -> Option<u64> {
    let scaled = ((base as f64) * multiplier).ceil();
    (scaled.is_finite() && scaled <= u64::MAX as f64)
        .then_some(scaled as u64)?
        .checked_add(extra)
}

impl Language {
    pub fn effective_limits(&self, time_ms: u64, memory_mb: u64, stack_mb: u64) -> EffectiveLimits {
        let time = ((time_ms as f64) * self.run.time_multiplier)
            .ceil()
            .max(0.0) as u64;
        let time = time.saturating_add(self.run.time_extra_ms);
        let memory = ((memory_mb as f64) * self.run.memory_multiplier)
            .ceil()
            .max(0.0) as u64;
        let memory = memory.saturating_add(self.run.memory_extra_mb);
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
