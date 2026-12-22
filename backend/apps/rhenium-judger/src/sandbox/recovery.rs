use super::{
    files::{RemoteFileCache, RemoteFileGuard},
    protocol::{RunRequest, RunResult, SandboxStatus},
    SandboxClient, SandboxError, SandboxErrorKind, SandboxResult,
};
use crate::{
    languages::LanguagesRegistry,
    spj::{CheckerCache, CompileFailure, CompiledChecker},
};
use rhenium_core::ProblemId;
use std::sync::Arc;

pub struct CheckerRecovery<'a> {
    pub cache: &'a CheckerCache,
    pub checker: &'a CompiledChecker,
    pub problem_id: ProblemId,
    pub judge_version: i64,
    pub mode: &'a str,
    pub code: &'a str,
    pub language: &'a str,
    pub languages: &'a LanguagesRegistry,
}

pub struct RecoveryData<'a> {
    pub input_bytes: Option<&'a [u8]>,
    pub answer_bytes: Option<&'a [u8]>,
    pub checker: Option<CheckerRecovery<'a>>,
}

struct Dependency {
    old_id: String,
    names: Vec<&'static str>,
    bytes: Option<Vec<u8>>,
}

pub struct RecoveredRun {
    pub results: Vec<RunResult>,
    pub request: RunRequest,
    pub guards: Vec<Arc<RemoteFileGuard>>,
    _checkers: Vec<CompiledChecker>,
}

pub async fn run_with_recovery(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    request: &RunRequest,
    data: RecoveryData<'_>,
) -> SandboxResult<Vec<RunResult>> {
    Ok(run_with_recovery_owned(client, cache, request, data)
        .await?
        .results)
}

pub async fn run_with_recovery_owned(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    request: &RunRequest,
    data: RecoveryData<'_>,
) -> SandboxResult<RecoveredRun> {
    let first = match client.run(request).await {
        Ok(results) if !is_file_error(&results) => {
            return Ok(RecoveredRun {
                results,
                request: request.clone(),
                guards: Vec::new(),
                _checkers: Vec::new(),
            });
        }
        Ok(results) => Ok(results),
        Err(error) if error.kind == SandboxErrorKind::MissingFile => Err(error),
        Err(error) => return Err(error),
    };
    let failed_id = first
        .as_ref()
        .err()
        .and_then(|error| error.file_id.as_deref());
    let file_names: Vec<&str> = first
        .as_ref()
        .ok()
        .into_iter()
        .flatten()
        .filter(|result| SandboxStatus::parse(&result.status) == SandboxStatus::File)
        .flat_map(|result| result.file_error.iter().map(|error| error.name.as_str()))
        .collect();
    let generic_file_error = first.as_ref().ok().is_some_and(|results| {
        results
            .iter()
            .any(|result| SandboxStatus::parse(&result.status) == SandboxStatus::File)
            && file_names.is_empty()
    });

    let mut dependencies = collect_dependencies(request, &data);
    let mut selected = Vec::new();
    for dependency in dependencies.drain(..) {
        let selected_by_id = failed_id == Some(dependency.old_id.as_str());
        let selected_by_name = file_names.iter().any(|failed_name| {
            dependency
                .names
                .iter()
                .any(|dependency_name| names_match(failed_name, dependency_name))
        });
        let selected_by_fallback = generic_file_error && !selected_by_id && file_names.is_empty();
        if selected_by_id || selected_by_name || selected_by_fallback {
            selected.push(dependency);
        }
    }
    if selected.is_empty() {
        let mut results = first?;
        for guard in temporary_output_guards(client, request, &results) {
            guard.cleanup_best_effort().await;
        }
        for result in &mut results {
            result.file_ids.clear();
        }
        return Ok(RecoveredRun {
            results,
            request: request.clone(),
            guards: Vec::new(),
            _checkers: Vec::new(),
        });
    }

    let temporary_outputs = first
        .as_ref()
        .ok()
        .map(|results| temporary_output_guards(client, request, results))
        .unwrap_or_default();
    let outcome = async {
        let mut replacements = Vec::<(String, String)>::new();
        let mut guards = Vec::<Arc<RemoteFileGuard>>::new();
        let mut checkers = Vec::<CompiledChecker>::new();
        for dependency in selected {
            let new_id = if dependency.names.contains(&"checker") {
                let recovery = data.checker.as_ref().ok_or_else(|| {
                    SandboxError::missing_file(
                        dependency.old_id.clone(),
                        "checker recovery metadata is unavailable",
                    )
                })?;
                recovery.cache.invalidate(recovery.checker).await;
                let checker = recovery
                    .cache
                    .compile(
                        recovery.problem_id,
                        recovery.judge_version,
                        recovery.mode,
                        recovery.code,
                        recovery.language,
                        recovery.languages,
                    )
                    .await
                    .map_err(|failure| match failure {
                        CompileFailure::Sandbox(error) => error,
                        CompileFailure::Rejected(message) => {
                            SandboxError::new(SandboxErrorKind::InvalidResponse, message)
                        }
                    })?;
                let id = checker.file_id().to_owned();
                checkers.push(checker);
                id
            } else {
                let bytes = dependency.bytes.as_deref().ok_or_else(|| {
                    SandboxError::missing_file(
                        dependency.old_id.clone(),
                        "remote file recovery bytes are unavailable",
                    )
                })?;
                cache.invalidate(&dependency.old_id).await;
                let guard = cache.get_or_upload(bytes).await?;
                let id = guard
                    .id()
                    .ok_or_else(|| {
                        SandboxError::new(
                            SandboxErrorKind::InvalidResponse,
                            "remote cache returned an inactive guard",
                        )
                    })?
                    .to_owned();
                guards.push(guard);
                id
            };
            replacements.push((dependency.old_id, new_id));
        }

        let mut retry = request.clone();
        for command in &mut retry.cmd {
            for file in command
                .files
                .iter_mut()
                .flatten()
                .chain(command.copy_in.values_mut())
            {
                let Some(old_id) = file.file_id() else {
                    continue;
                };
                let Some((_, new_id)) = replacements
                    .iter()
                    .find(|(candidate, _)| candidate == old_id)
                else {
                    continue;
                };
                file.replace_file_id(new_id.clone());
            }
        }
        client.run(&retry).await.map(|results| RecoveredRun {
            results,
            request: retry,
            guards,
            _checkers: checkers,
        })
    }
    .await;
    for guard in temporary_outputs {
        guard.cleanup_best_effort().await;
    }
    outcome
}

fn temporary_output_guards(
    client: &Arc<dyn SandboxClient>,
    request: &RunRequest,
    results: &[RunResult],
) -> Vec<Arc<RemoteFileGuard>> {
    let protected_ids: Vec<_> = request
        .cmd
        .iter()
        .flat_map(|command| {
            command
                .files
                .iter()
                .flatten()
                .chain(command.copy_in.values())
                .filter_map(|file| file.file_id())
        })
        .collect();
    let mut output_ids = Vec::new();
    for (command_index, command) in request.cmd.iter().enumerate() {
        let Some(result) = results.get(command_index) else {
            continue;
        };
        for output in &command.copy_out_cached {
            let name = output.strip_suffix('?').unwrap_or(output);
            let Some(id) = result
                .file_ids
                .get(output)
                .or_else(|| result.file_ids.get(name))
                .and_then(|id| super::valid_file_id(Some(id)))
            else {
                continue;
            };
            if !protected_ids.contains(&id.as_str()) && !output_ids.contains(&id) {
                output_ids.push(id);
            }
        }
    }
    output_ids
        .into_iter()
        .map(|id| Arc::new(RemoteFileGuard::new(client.clone(), id)))
        .collect()
}

fn is_file_error(results: &[RunResult]) -> bool {
    results
        .iter()
        .any(|result| SandboxStatus::parse(&result.status) == SandboxStatus::File)
}

fn collect_dependencies(request: &RunRequest, data: &RecoveryData<'_>) -> Vec<Dependency> {
    let mut dependencies = Vec::new();
    for command in &request.cmd {
        for (name, file) in command
            .files
            .iter()
            .enumerate()
            .filter_map(|(index, file)| {
                file.as_ref()
                    .map(|file| (if index == 0 { "stdin" } else { "" }, file))
            })
        {
            if name == "stdin" {
                push_dependency(&mut dependencies, file.file_id(), name, data.input_bytes);
            }
        }
        for (name, file) in &command.copy_in {
            let normalized = match name.as_str() {
                "stdin" | "in" => "stdin",
                "ans" => "ans",
                "checker" | "interactor" => "checker",
                _ => continue,
            };
            let bytes = if normalized == "stdin" {
                data.input_bytes
            } else if normalized == "ans" {
                data.answer_bytes
            } else {
                None
            };
            push_dependency(&mut dependencies, file.file_id(), normalized, bytes);
        }
    }
    if let Some(recovery) = &data.checker {
        let id = recovery.checker.file_id().to_owned();
        if !dependencies
            .iter()
            .any(|dependency| dependency.old_id == id)
        {
            dependencies.push(Dependency {
                old_id: id,
                names: vec!["checker"],
                bytes: None,
            });
        } else if let Some(dependency) = dependencies
            .iter_mut()
            .find(|dependency| dependency.old_id == id)
        {
            if !dependency.names.contains(&"checker") {
                dependency.names.push("checker");
            }
        }
    }
    dependencies
}

fn push_dependency(
    dependencies: &mut Vec<Dependency>,
    id: Option<&str>,
    name: &'static str,
    bytes: Option<&[u8]>,
) {
    let Some(bytes) = bytes else {
        return;
    };
    if let Some(id) = id {
        if let Some(dependency) = dependencies
            .iter_mut()
            .find(|dependency| dependency.old_id == id)
        {
            if !dependency.names.contains(&name) {
                dependency.names.push(name);
            }
            return;
        }
        dependencies.push(Dependency {
            old_id: id.to_owned(),
            names: vec![name],
            bytes: Some(bytes.to_vec()),
        });
    }
}

fn names_match(failed: &str, dependency: &str) -> bool {
    match dependency {
        "stdin" => matches!(failed, "stdin" | "in"),
        "ans" => failed == "ans",
        "checker" => matches!(failed, "checker" | "interactor"),
        _ => false,
    }
}
