use rhenium_core::{
    InternalJudgeTask, JudgeCaseMode, JudgeResultState, JudgeStatus, ProblemId, SubmissionId,
};
use rhenium_infra::config::JudgerConfig;
use rhenium_judger::{
    executor::JudgeExecutor, languages::LanguagesRegistry, sandbox::HttpGoJudgeClient,
};
use std::{sync::Arc, time::Duration};
use tokio::sync::mpsc;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn canonical_profiles_preserve_compile_flags_and_acm_limits() -> TestResult {
    let registry = LanguagesRegistry::load(&JudgerConfig::from_lookup(|_| None)?)?;
    assert_eq!(registry.all().count(), 12);
    for (name, standard, optimized, spj) in [
        ("C++ 11", "-std=c++11", false, true),
        ("C++ 11 With O2", "-std=c++11", true, true),
        ("C++ 17", "-std=c++17", false, true),
        ("C++ 17 With O2", "-std=c++17", true, true),
        ("C++ 20", "-std=c++20", false, true),
        ("C++ 20 With O2", "-std=c++20", true, true),
        ("C 11", "-std=c11", false, false),
        ("C 11 With O2", "-std=c11", true, false),
    ] {
        let profile = registry.get(name).ok_or("missing C/C++ profile")?;
        let compile = profile.compile.as_ref().ok_or("missing C/C++ compiler")?;
        assert_eq!(profile.is_spj, spj, "{name}");
        assert!(compile.args.iter().any(|arg| arg == standard), "{name}");
        assert_eq!(
            compile.args.iter().any(|arg| arg == "-O2"),
            optimized,
            "{name}"
        );
        let limits = profile.effective_limits(1000, 256, 64);
        assert_eq!(
            (limits.time_ms, limits.memory_bytes),
            (1000, 256 * 1_048_576)
        );
    }
    for (name, time, memory) in [
        ("Python 3", 3000, 320),
        ("Java 17", 2000, 576),
        ("Rust", 1000, 256),
        ("Go", 1000, 320),
    ] {
        let profile = registry.get(name).ok_or("missing language profile")?;
        assert!(!profile.is_spj, "{name}");
        let limits = profile.effective_limits(1000, 256, 64);
        assert_eq!(
            (limits.time_ms, limits.memory_bytes),
            (time, memory * 1_048_576)
        );
    }
    Ok(())
}

#[tokio::test]
async fn alias_is_rejected_with_language_name_in_finished_result() -> TestResult {
    let config = JudgerConfig::from_lookup(|_| None)?;
    let registry = Arc::new(LanguagesRegistry::load(&config)?);
    let sandbox = Arc::new(HttpGoJudgeClient::new(
        "http://127.0.0.1:1".to_owned(),
        String::new(),
        Duration::from_secs(1),
        1,
    )?);
    let executor = JudgeExecutor::new(&config, sandbox, registry)?;
    let task = InternalJudgeTask {
        submit_id: SubmissionId::new(1).ok_or("invalid submission ID")?,
        problem_id: ProblemId::new(1000).ok_or("invalid problem ID")?,
        contest_id: None,
        problem_judge_version: 1,
        submission_judge_version: 1,
        time_limit_ms: 1000,
        memory_limit_mb: 256,
        stack_limit_mb: 64,
        language_id: 1,
        language_name: "C++17".to_owned(),
        compile_command: None,
        judge_mode: "default".to_owned(),
        judge_case_mode: JudgeCaseMode::FailFast,
        remove_end_blank: true,
        spj_code: None,
        spj_language: None,
        code: "int main() {}".to_owned(),
        cases: vec![],
    };
    let (updates, mut results) = mpsc::channel(1);
    let outcome = executor
        .execute_with_outcome(Arc::new(task), "catalog-test", updates)
        .await;
    assert_eq!(outcome.result.state, JudgeResultState::Finished);
    assert_eq!(outcome.result.status, JudgeStatus::SystemError);
    assert_eq!(
        outcome.result.error_message.as_deref(),
        Some("unsupported language: C++17")
    );
    assert!(!outcome.retryable);
    assert!(results.recv().await.is_none());
    Ok(())
}
