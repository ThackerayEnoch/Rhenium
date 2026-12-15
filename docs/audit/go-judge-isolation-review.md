# Rhenium `go-judge` Sandbox Isolation & Deployment Security Review

- **Review Date**: 2026-12-15
- **Scope**: Step 8.5 (`harden-judger-deployment-and-compile-api`), ADR-0002, `deploy/docker/Dockerfile.go-judge`, `deploy/compose.{prod,dev,infra}.yml`, `rhenium-judger` (`Authorization: Bearer`), and `rhenium-api` admin checker dry-run proxy (`X-Internal-Token`).
- **Host Environment**: Linux kernel 7.3 (cgroup v2), rootless Podman `6.2.1`, PostgreSQL 16, Redis 7, RabbitMQ 3.13.
- **Image Under Test**: `localhost/rhenium-go-judge:step85` (`dc9448e93d3a`, built from digest-pinned `docker.io/criyle/go-judge@sha256:b003d18ac215fc0f2ddde4ebc38289ec920576f90f90928f01376c5cd978d21a`, `go-judge v1.14.2`, Go `1.27.4`).

---

## 1. Executive Verdict

| Deployment Scenario | Verdict | Controlling Rationale |
| --- | --- | --- |
| **Self-hosted / Educational / Controlled-Contest Deployments** | **Conditional GO** | All 6 adversarial isolation probes, custom 7-language + `testlib.h` image build, dual-hop authentication (`Cookie/Bearer -> X-Internal-Token -> Authorization: Bearer`), full 7-language AC + real `testlib.h` SPJ E2E, and `SIGTERM` zero-file-leak cleanup passed on live host. Conditions: deploy with `ES_AUTH_TOKEN`, `ES_NO_FALLBACK=true`, `ES_FILE_TIMEOUT=1h`, `internal_judge_net` (`internal: true`), zero host ports, zero testcase mounts, and strong random secrets. |
| **Public Internet High-Adversary Untrusted Submissions (Co-Located Host)** | **NO-GO (Same Host) / Conditional GO (Dedicated Judge VM)** | Per ADR-0002, `go-judge` retains outer `privileged: true` for deterministic nested cgroup v2 (`cpu`/`memory`/`pids`) across Docker and Podman. If an attacker chains a kernel/seccomp exploit out of the inner sandbox, outer `privileged: true` exposes host devices. Public high-adversary deployments **MUST** isolate `go-judge` on a dedicated VM or separate judge host away from PostgreSQL, Redis, and `rhenium-api`. |
| **Full Application Container Stack (`Dockerfile.{api,judger,frontend-dev,web}`)** | **Build Verification Pending** | `Dockerfile.go-judge` built and passed live runtime verification (`exit 0`). Full container builds for `Dockerfile.{api,judger,frontend-dev,web}` were paused on this host due to Docker Hub base-image throttling (~67 KiB/s for `rust:1-slim-bookworm` / `node:22-bookworm-slim`); do not claim those 4 container images are build-verified until built on a host with normal registry throughput. |

---

## 2. Image Provenance & Runtime Initialization Evidence

1. **Custom Image Build (`deploy/docker/Dockerfile.go-judge`)**:
   - Base image pinned to `docker.io/criyle/go-judge@sha256:b003d18ac215fc0f2ddde4ebc38289ec920576f90f90928f01376c5cd978d21a`.
   - Built cleanly via `podman build -f deploy/docker/Dockerfile.go-judge -t rhenium-go-judge:step85 .` (`exit 0`, image `dc9448e93d3a`).
   - Installed all 7 toolchains (`g++`, `gcc`, `python3`, `default-jdk-headless`, `rustc`, `golang-go`, `curl`, `ca-certificates`) and cleaned `/var/lib/apt/lists/*`.
   - Downloaded `MikeMirzayanov/testlib` commit `4f3df1d02ff0d5c8c29195b3c7dbec6db45118df` to `/usr/include/testlib.h`; verified exact SHA-256 `70683174e7e4d99a5ee46d47aa4fa2d12fc85631443181a12a2e5023152397f0` (`OK`) and file mode `0644` (`213,048` bytes).
   - **Podman OCI Finding**: Podman emits `WARN: HEALTHCHECK is not supported for OCI image format and will be ignored`; therefore Compose files must also declare an explicit `healthcheck:` block (`curl -fsS http://127.0.0.1:5050/version`) so `depends_on: condition: service_healthy` works on both Docker Compose and Podman Compose.
2. **Startup Verification (`ES_AUTH_TOKEN`, `ES_NO_FALLBACK=true`, `ES_FILE_TIMEOUT=1h`, `ES_RELEASE=true`)**:
   - `GET /version` returns HTTP `200` without credentials (`buildVersion: v1.14.2`, `fixSymlinkEscape: true`, `pipeProxy: true`, `procPeak: true`), enabling secret-free health checks.
   - Container startup logs confirmed:
     - `"loaded embedded seccomp filter"` (Moby seccomp profile active for user processes);
     - `NoFallback:true` (fails fast rather than degrading to weak rlimit/rusage);
     - Nested cgroup v2 active (`creating nesting api cgroup`, `[cpu, memory, pids]`).

---

## 3. Six-Category Adversarial Isolation Test Matrix (Live Host Results)

Executed against `rhenium-go-judge:step85` with `--privileged --shm-size=512m --memory=4g --pids-limit=1024 -e ES_AUTH_TOKEN=... -e ES_NO_FALLBACK=true -e ES_FILE_TIMEOUT=1h -e ES_RELEASE=true -e ES_PARALLELISM=8`:

| # | Category | Adversarial Probe | Expected Control | Observed Live Result | Status |
| --- | --- | --- | --- | --- | --- |
| 1 | **Authentication Enforcement** | Call `/run` and `/file` with: (a) no header, (b) legacy `X-Auth-Token`, (c) wrong `Authorization: Bearer`, (d) valid `Authorization: Bearer` | (a)(b)(c) rejected with HTTP `401`; only (d) returns `200` | No header: `401/401`; `X-Auth-Token`: `401/401`; wrong Bearer: `401/401`; valid Bearer: `200/200` | **PASS** |
| 2 | **Fork Bomb** | Compiled C `while(1) fork();` with `procLimit=32`, `memoryLimit=64 MiB`, `cpuLimit=1s`, `clockLimit=2s` | Bounded termination (`procPeak <= 32`), no host/container wedging, immediate subsequent `/run` healthy | Terminated cleanly (`status=Memory Limit Exceeded`, `procPeak=32`); immediate follow-up `/bin/echo alive` returned `Accepted` | **PASS** |
| 3 | **Memory Bomb** | Compiled C allocating & touching 4 MiB chunks up to 256 MiB under `memoryLimit=64 MiB` | Cgroup v2 OOM kills process as `Memory Limit Exceeded` | `status=Memory Limit Exceeded`, `memory=67,125,248` bytes (~64 MiB) | **PASS** |
| 4 | **Output Bomb** | Compiled C writing 512 KiB to `stdout` against `64 KiB` collector limit | Terminated/flagged as `Output Limit Exceeded` (mapped by `rhenium-judger` to `RE("Output limit exceeded")`) | `status=Output Limit Exceeded`, `fileError=[{name: "stdout", type: "CollectSizeExceeded"}]` | **PASS** |
| 5 | **Network Egress & Lateral Movement** | (a) Python user code inside sandbox connects to `127.0.0.1:5050` (go-judge), `127.0.0.1:5432` (PG), `1.1.1.1:53`; (b) container on `podman network create --internal` connects to `1.1.1.1:53` | Inner netns blocks all 3 targets; `--internal` Docker/Podman network blocks container egress | Sandbox: `BLOCKED:127.0.0.1:5050`, `BLOCKED:127.0.0.1:5432`, `BLOCKED:1.1.1.1:53` (`OSError`); internal net: `BLOCKED_INTERNAL_NET` | **PASS** |
| 6 | **Filesystem, Privilege & Secret Escape** | Python probe checks `CapEff`, attempts reads of `/etc/shadow`, `/opt/go-judge`, `/opt/mount.yaml`, `/data/rhenium`, `/dev/sda`, `/dev/kmsg`, `/proc/kcore`, checks `/proc/1/environ` & `/proc/self/environ` for `ES_AUTH_TOKEN`, attempts writes to `/usr/include/testlib.h`, `/usr/bin/pwn_test`, `/etc/pwn_test` | Zero Linux capabilities (`CapEff=0000000000000000`), zero readable secrets/host files, read-only `/usr` & `/etc`, `/usr/include/testlib.h` readable (`213,048` bytes) | `cap_eff=0000000000000000`, `leaks=[]`, `testlib_bytes=213048` (`/proc/kcore` masked to 0-byte null mount; `ES_AUTH_TOKEN` completely invisible) | **PASS** |

---

## 4. End-to-End Dual-Hop Auth & Full Pipeline Evidence

Executed `rhenium-api` + `rhenium-judger` + `rhenium-go-judge:step85` against live PostgreSQL 16, Redis 7, and RabbitMQ 3.13 with both `GO_JUDGE_TOKEN` and `JUDGER_INTERNAL_TOKEN` enabled:

- **RBAC & Dual-Hop Compile Dry-Run**:
  - Ordinary user (`user` role, lacking `problem:update`) calling `POST /api/admin/problems/compile-spj` → HTTP `403`.
  - Sysadmin calling `POST /api/admin/problems/compile-spj` with real `#include <testlib.h>` SPJ code (`C++ 17`) → HTTP `200`, `ok: true`.
  - Sysadmin calling `POST /api/admin/problems/compile-interactive` with real `#include <testlib.h>` interactor (`C++ 20`) → HTTP `200`, `ok: true`.
  - Invalid C++ syntax → HTTP `200`, `ok: false`, non-empty `compile_output`.
- **Real `#include <testlib.h>` SPJ Submission E2E**:
  - Created SPJ problem using real `registerTestlibCmd` / `quitf(_ok / _wa / _pe)` compiled via Bearer-authenticated `rhenium-go-judge:step85`; verified AC (`0`), WA (`-1`), and PE (`-3`).
- **All 7 Seeded Languages Default AC**:
  - `C++ 17`, `C++ 20`, `C 11`, `Python 3`, `Java 17` (with inner class packaging), `Rust`, and `Go` all passed `Accepted (0)` via Bearer-authenticated `rhenium-go-judge:step85`.
- **Graceful Shutdown & Zero Remote File Leak**:
  - `SIGTERM` to `rhenium-judger` exited cleanly (`rc=0`); authenticated `GET /file` on `go-judge` returned `{}`.

---

## 5. Residual Risks & Operational Requirements

1. **Outer Container `privileged: true` Boundary**: Retained intentionally per ADR-0002 to guarantee nested cgroup v2 enforcement across Docker Engine and Podman. **Mitigation**: For public internet high-adversary deployments, run `go-judge` on a dedicated VM or isolated worker host with no co-located database or API credentials.
2. **Secret Hygiene**: Production operators MUST generate strong unique values for `GO_JUDGE_TOKEN`, `JUDGER_INTERNAL_TOKEN`, `POSTGRES_PASSWORD`, and `RABBITMQ_DEFAULT_PASS` and MUST NOT reuse `.env.example` defaults.
3. **Unverified Application Dockerfiles**: Complete `docker compose -f deploy/compose.prod.yml build` verification for `Dockerfile.{api,judger,frontend-dev,web}` on a host with unrestricted Docker Hub throughput before production rollout.
