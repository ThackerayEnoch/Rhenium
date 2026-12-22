# ADR-0002: `go-judge` Privileged Defense-in-Depth, Custom 7-Language Toolchain Image, and Dual-Hop Admin Compile Dry-Run

- **Status**: Accepted
- **Date**: 2026-12-15
- **Context**: Step 8.5 (`harden-judger-deployment-and-compile-api`)

## Context

Step 8 verified the stateless `rhenium-judger` engine end-to-end against a locally provisioned `criyle/go-judge` container, while deferring container image reproducibility, production Compose security controls, and adversarial sandbox verification to Step 8.5.

Pre-plan reconnaissance against real `criyle/go-judge` (`@sha256:b003d18ac215fc0f2ddde4ebc38289ec920576f90f90928f01376c5cd978d21a`) uncovered four concrete operational and security gaps:

1. **Authentication Header Mismatch (P0)**: When `go-judge` runs with `ES_AUTH_TOKEN`, `/run` and `/file` strictly require `Authorization: Bearer <token>` (`X-Auth-Token` and `Authorization: Token` return HTTP `401`; `/version` remains unauthenticated `200` for secret-free health checks). `rhenium-judger`'s `HttpGoJudgeClient` was sending `X-Auth-Token`.
2. **Broken Judger Container Build**: `deploy/docker/Dockerfile.judger` copied only `backend/`, omitting `config/languages.toml` required at compile time by `include_str!("../../../../config/languages.toml")`, and created `/data/rhenium/testcases` instead of `/data/rhenium/judge/testcase`.
3. **Minimal Official Sandbox Image**: Upstream `criyle/go-judge` ships a bare Debian 13 userspace with no compilers or `testlib.h`.
4. **Non-Privileged Portability Fragility**: Removing `privileged: true` from `go-judge` requires runtime-specific flags (`--security-opt unmask=ALL` on Podman vs `systempaths=unconfined` on Docker Engine, plus kernel/LSM-sensitive capability lists) where any mismatch breaks nested cgroup v2 or forces silent fallback to weak `rlimit` isolation; moreover, `CAP_SYS_ADMIN` plus writable cgroupfs yields nearly identical outer-container privilege.

## Decisions

1. **Retain `privileged: true` on `go-judge` with Mandatory Defense-in-Depth**:
   - Follow upstream `criyle/go-judge` guidance by retaining `privileged: true` in Compose so nested cgroup v2 (`cpu`, `memory`, `pids`), Linux namespaces (`user`/`pid`/`net`/`mnt`/`ipc`/`uts`), and the embedded Moby seccomp filter (`uid/gid=1536`) initialize reliably across Docker Engine and Podman hosts.
   - Enforce every inner and perimeter defense layer without exception:
     - `ES_NO_FALLBACK=true` (fail fast rather than degrade to weak `rlimit`/`rusage` mode);
     - `ES_AUTH_TOKEN` mandatory in production (`${GO_JUDGE_TOKEN:?Set GO_JUDGE_TOKEN}`) and set in dev/infra, paired with `HttpGoJudgeClient` sending `Authorization: Bearer <token>`;
     - `ES_FILE_TIMEOUT=1h` and `ES_RELEASE=true` (defense-in-depth filestore GC even on hard judger crash);
     - Zero testcase volume mounts on `go-judge`;
     - Network isolation: `internal_judge_net` (`internal: true`, no host ports, no egress) in production; loopback-only `${DEV_BIND_HOST:-127.0.0.1}:5050:5050` in dev/infra;
     - Outer container resource caps (`mem_limit`, `pids_limit`, `shm_size`) and secret-free `/version` `HEALTHCHECK`.
   - **Residual Risk & Deployment Verdict Policy**:
     - If an attacker chains a kernel/seccomp exploit out of `go-judge`'s inner sandbox, outer `privileged: true` exposes host devices.
     - Therefore, passing all 6 adversarial test categories justifies **Conditional GO** for self-hosted, educational, and controlled-contest deployments; **public internet high-adversary deployments MUST run `go-judge` on a dedicated VM or isolated judge host** separated from PostgreSQL, Redis, and `rhenium-api`.

2. **Reproducible Custom `deploy/docker/Dockerfile.go-judge`**:
   - Pin base image to `docker.io/criyle/go-judge@sha256:b003d18ac215fc0f2ddde4ebc38289ec920576f90f90928f01376c5cd978d21a`.
   - Install all 7 language toolchains (`g++`, `gcc`, `python3`, `default-jdk-headless`, `rustc`, `golang-go`) plus `curl` for `/version` `HEALTHCHECK`.
   - Install standard `MikeMirzayanov/testlib` (`4f3df1d02ff0d5c8c29195b3c7dbec6db45118df`, verified via `sha256sum` `70683174e7e4d99a5ee46d47aa4fa2d12fc85631443181a12a2e5023152397f0`) at `/usr/include/testlib.h` (read-only inside sandbox `/usr` bind mount).

3. **Dual-Hop Admin Checker Compile Dry-Run (`rhenium-api` → `rhenium-judger` → `go-judge`)**:
   - Add env-only redacted `ApiConfig.judger_internal_token` (`JUDGER_INTERNAL_TOKEN`, rejected in TOML).
   - Expose `POST /api/admin/problems/compile-spj` and `POST /api/admin/problems/compile-interactive` in `rhenium-api`'s `authenticated` tier protected by `problem:update` permission middleware.
   - Fail closed with HTTP `503` when `JUDGER_INTERNAL_TOKEN` is unset, validate payload before forwarding with `X-Internal-Token` and bounded HTTP timeout, redact upstream failures, and sync OpenAPI + TypeScript contracts.

## Consequences

- **Positive**: Reliable nested cgroup v2 isolation across Docker and Podman; zero-surprise 7-language + `testlib.h` container builds; verified end-to-end dual-hop authentication (`Cookie/Bearer → X-Internal-Token → Authorization: Bearer`); full container build and adversarial verification evidence.
- **Trade-offs**: Custom `go-judge` image is larger (~1–1.5 GB) due to full 7-language toolchains; public high-adversary deployments require VM/host-level separation for the `go-judge` service.

## Amendment (2026-12-22)

- Use the container's disk-backed `ES_DIR=/var/lib/go-judge` with mode `0700` and retain zero testcase mounts. Replace the previous one-hour in-memory filestore setting with a default `ES_FILE_TIMEOUT=10m`. Compose shares `GO_JUDGE_FILE_TIMEOUT` between go-judge and the judger. Use a Go duration with an `s`, `m`, or `h` unit in Compose, for example `600s`. Bare integer seconds are accepted only by the standalone native judger.
- The minimum timeout is `61s`. The checker cache TTL is the smaller of four fifths of the file timeout (rounded down) and the timeout minus 60 seconds. The default TTL is 480 seconds.
- The dev/infra defaults are a `2g` container hard limit, four concurrent runs, and a `1536MiB` Go soft memory limit. Production defaults are `4g`, eight runs, and `3GiB`, with independent production overrides. Render the effective settings with a dedicated production env file and migrate overrides for memory, process limits, and concurrency to `GO_JUDGE_PROD_*` and `JUDGER_PROD_MAX_CONCURRENCY` before cutover.
- For high-memory problems, budget the container hard `mem_limit` above concurrent peak task memory plus runtime headroom, including any Java memory compensation. Set the Go soft `GOMEMLIMIT` for the Go runtime separately and leave room within the container limit for sandbox processes. A task actually allocating 2048 MiB needs more than a `2g` container even at concurrency one.
- Verify the disk filestore and the complete 3,000-submission rejudge in an isolated environment before declaring the OOM fix verified. The original privileged-container risk assessment and production host isolation requirement still apply.
