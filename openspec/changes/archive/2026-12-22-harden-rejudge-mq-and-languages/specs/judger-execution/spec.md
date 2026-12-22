## MODIFIED Requirements

### Requirement: Structured language profiles compute ACM limits without shell interpolation
`rhenium-judger` MUST load language profiles from `config/languages.toml` (overridable via `RHENIUM_LANGUAGES_CONFIG`, embedded fallback) for all 12 seeded languages (`C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`, `Python 3`, `Java 17`, `Rust`, `Go`) using argv arrays, exact canonical name lookup (no runtime alias fallback), and explicit ACM compensation. Only `Java 17` compilation MAY invoke a fixed `/bin/sh -c` jar command.

#### Scenario: ACM language compensation scales Java and Python limits deterministically
- **WHEN** `rhenium-judger` computes effective execution limits for a problem with `time_limit_ms = 1000` and `memory_limit_mb = 256`
- **THEN** all C++ and C variants (`C++ 11`, `C++ 11 With O2`, `C++ 17`, `C++ 17 With O2`, `C++ 20`, `C++ 20 With O2`, `C 11`, `C 11 With O2`) and `Rust` receive `1000 ms` and `256 MiB`, `Go` receives `1000 ms` and `320 MiB`, `Java 17` receives `2000 ms` and `576 MiB`, and `Python 3` receives `3000 ms` and `320 MiB`
- **AND** `With O2` C/C++ profiles include `-O2` in their compile argv while non-`With O2` C/C++ profiles omit `-O2`

#### Scenario: Interpreted language skips Compiling intermediate state
- **WHEN** `rhenium-judger` executes a `Python 3` submission whose language profile has no compilation step
- **THEN** it publishes `Started` directly with `status = Judging (7)` rather than `Compiling (6)`

#### Scenario: Unregistered language fails closed with an explicit error detail
- **WHEN** `rhenium-judger` receives a task whose `language_name` is not present in the loaded 12-language registry
- **THEN** it finishes the task with `JudgeStatus::SystemError` and a non-empty `error_message` identifying the unsupported language name
