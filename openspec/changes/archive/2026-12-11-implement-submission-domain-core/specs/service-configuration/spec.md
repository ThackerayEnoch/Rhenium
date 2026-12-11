## ADDED Requirements

### Requirement: API configuration externalizes submission cooldown and per-minute rate-limit bounds
`ApiConfig` MUST expose `SubmissionConfig` (`cooldown_secs` defaulting to `3`, env `SUBMISSION_COOLDOWN_SECS`; `max_per_minute` defaulting to `20`, env `SUBMISSION_MAX_PER_MINUTE`) under `[submission]` in `config/api.example.toml`, rejecting `max_per_minute == 0`, `max_per_minute > 10000`, or `cooldown_secs > 3600`, while `JudgerConfig` MUST reject the `[submission]` section.

#### Scenario: Submission rate-limit settings honor TOML and environment precedence while judger rejects API submission config
- **WHEN** `ApiConfig` loads `[submission]` from TOML with `SUBMISSION_COOLDOWN_SECS` and `SUBMISSION_MAX_PER_MINUTE` overrides
- **THEN** environment variables take precedence over TOML and defaults, invalid bounds fail fast, and `JudgerConfig` refuses any TOML containing `[submission]`
