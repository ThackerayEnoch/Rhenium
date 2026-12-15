# Rhenium 判题域（无状态判题执行引擎与 go-judge 真实接入）设计文档

- **状态日期**：2026-12-15
- **覆盖范围**：步骤八 —— 归档 OpenSpec 变更 `2026-12-15-implement-judger-engine`（`rhenium-judger` 无状态判题引擎、`go-judge` 真实接入、7 语言结构化配置、SPJ 与 Interactive、判题协议与内部编译端点）。
- **衔接前置设计文档**：[`docs/monitor-domain-design.md`](monitor-domain-design.md)、[`docs/contest-domain-design.md`](contest-domain-design.md)、[`docs/problem-domain-design.md`](problem-domain-design.md)。
- **对应基线提交**：`4d7e9c4` — `feat(judger): implement stateless rhenium-judger engine with real go-judge integration`（58 个文件，+4706 / -147）。

> **事实口径**：本文所有符号、配置值、SQL 与协议细节均以 `4d7e9c4` 快照为准，可用 `git show 4d7e9c4:<path>` 复核。凡标注"宿主机记录"的验证数字来自归档与 Owner 实测记录，本地未复跑（步骤八任务明令禁止执行 `cargo`）。

---

## 1. 架构边界与结构

### 1.1 无状态隔离边界

`rhenium-judger` 是纯工作进程：**不连 PostgreSQL（无 `sqlx`）、不连 Redis（无 `redis`）、不依赖任何业务域 crate**（`rhenium-auth`/`user`/`problem`/`contest`/`submission`/`monitor` 一律不引入）。其依赖只有 `rhenium-core`、`rhenium-infra` 与既有 workspace 库，`backend/` 侧零新增外部包版本（仅把已锁定的 `sha2` 显式暴露进 `[workspace.dependencies]`）。

```
rhenium-api ──(judge.task)──▶ rhenium-judger ──(POST /run, POST/DELETE /file)──▶ go-judge
     ▲                              │
     └──────(judge.result)──────────┘
     └──(GET /health, /metrics/system, POST /internal/compile-*)──▶ rhenium-judger
```

- 测试点只在 **judger 本地**：`<DATA_DIR>/judge/testcase/problem_{id}/`，一律经 `StoragePaths::resolve_existing_file_within` 读取（拒绝路径穿越与符号链接）。
- **`go-judge` 零测试点卷挂载**：沙箱只拿到输入内容（inline 或临时 `fileId`），永远看不到测试点目录。

### 1.2 跨 crate 契约增量

| 位置 | 增量 |
| --- | --- |
| `db/migrations/0004_problem_judge_case_mode.sql` | `problem.judge_case_mode VARCHAR(16) NOT NULL DEFAULT 'fail_fast' CHECK (IN ('fail_fast','all_cases'))` |
| `db/seed/001_init_rbac_languages.sql` | 种子语言 **5 → 7**：新增 `C++ 20`（`is_spj = TRUE`，`sort_order = 15`）与 `Go`（`is_spj = FALSE`，`sort_order = 60`） |
| `rhenium-core/src/judge.rs` | `enum JudgeCaseMode { FailFast, AllCases }`（`#[serde(default)]` 挂在 `InternalJudgeTask`，老消息缺字段即 `fail_fast`） |
| `rhenium-problem` | `ProblemWrite`/`ProblemDetailDto`/`AdminProblemDetailDto` 暴露 `judge_case_mode`；变更时递增 `judge_version` |
| `rhenium-submission` | `TaskMetadata` 透传 `judge_case_mode` 到 `judge.task` |
| `rhenium-infra` | `JudgerConfig` 新增 `node_id`、env-only `internal_token`（TOML 中出现即报错）、可选 `languages_config` |
| `rhenium-monitor` | `parse_judger_metrics` 解包 `ApiResponse.data` 信封，透出 `active_tasks` / `go_judge_reachable` |
| `contracts/openapi.json` | 路径与操作数**不变**（87 / 108），schema 226 → 227（新增 `JudgeCaseMode`） |

### 1.3 判题引擎的 17 个源文件

| 模块（`backend/apps/rhenium-judger/src/`） | 行数 | 职责 |
| --- | --- | --- |
| `languages.rs` | 163 | TOML schema、`include_str!` 内嵌默认 + `RHENIUM_LANGUAGES_CONFIG` 覆盖、启动校验、`effective_limits`、argv 构造 |
| `sandbox/protocol.rs` | 145 | `go-judge` `/run` 请求/响应 DTO、`X-Auth-Token` 头 |
| `sandbox/files.rs` | 202 | 有界 LRU `RemoteFileCache` + RAII `RemoteFileGuard` |
| `sandbox/mod.rs` | 259 | `SandboxClient` trait 与 `HttpGoJudgeClient`（超时、文件未命中单次重试） |
| `testcase.rs` | 82 | 本地测试点安全读取；≤1 MiB inline / >1 MiB 走远端缓存 |
| `compare.rs` | 65 | 单遍 `Default` 比较器（`\r\n` 归一、AC/PE/WA） |
| `spj.rs` | 210 | `moka` singleflight 编译缓存 + 驱逐清理 + dry-run 编译 |
| `executor/mod.rs` | 100 | 编排：编译 → 调度 → 节流 Progress → 终态聚合与脱敏 |
| `executor/cases.rs` | 291 | `fail_fast` 短路与 `all_cases` 有界子并发、终态优先级 |
| `executor/dispatch.rs` | 271 | 单 case 分派与进度上报 |
| `executor/default.rs` | 79 | 默认运行器 + `go-judge` 状态映射 |
| `executor/spj.rs` | 118 | SPJ：用户 `stdout` 缓存传递 + checker 执行与退出码分类 |
| `executor/interactive.rs` | 97 | 双代理 `pipeMapping` 与 interactor 优先级判定 |
| `consumer.rs` | 120 | `judge.task` 手动 ack、背压、毒丸 DLQ、confirm-ack 发布、优雅排空 |
| `http.rs` | 253 | `/health`、`/metrics/system`、常量时间令牌保护的内部编译端点 |
| `main.rs` | 94 | 装配与协调式优雅停机 |
| `lib.rs` | 8 | 模块导出 |

单文件最大 291 行，无巨型文件。

### 1.4 关键符号锚点

| 符号 | 位置（`backend/apps/rhenium-judger/src/`） |
| --- | --- |
| `Language::effective_limits` | `languages.rs:125` |
| `Language::run_args`（`{memory_mb}` 整数替换） | `languages.rs:138` |
| `map_result`（状态映射 + `time_ms`/`memory_kb` 换算） | `executor/default.rs:61` |
| `priority`（终态优先级） | `executor/cases.rs:280` |
| `all_cases` 子并发信号量 | `executor/cases.rs:117` |
| `run_interactive` / interactor 判定 | `executor/interactive.rs:17` / `:75` |
| `compare` | `compare.rs:8` |
| `RemoteFileCache` 上限常量 | `sandbox/files.rs:13` |
| `RemoteFileGuard` / `Drop` 兜底 | `sandbox/files.rs:131` / `:185` |
| 检查器缓存容量与 TTL、驱逐监听 | `spj.rs:47` / `:49` |
| `run_consumer`（背压信号量） | `consumer.rs:10` / `:21` |
| 路由表 / `/metrics/system` / 503 fail-closed | `http.rs:73` / `:82` / `:142` |

---

## 2. 核心架构决策与实测发现

### 2.1 七语言结构化 argv 与 ACM 补偿

`config/languages.toml`（157 行）以 `[[languages]]` 定义 7 种语言，字段全部 `#[serde(deny_unknown_fields)]`；编译与运行都是**纯 argv 数组**（除 Java 外零 shell）。

| 语言 | 编译 argv（要点） | 运行 argv（要点） | 时限/内存补偿 | run `proc_limit` |
| --- | --- | --- | --- | --- |
| C++ 17 / C++ 20 / C 11 | `g++ -O2 -std=c++17\|c++20` / `gcc -std=c11 -lm` | `./main` | 1.0× / 0ms / 1.0× / 0MB | 32 |
| Rust | `rustc -O --edition 2021` | `./main` | 1.0× / 1.0× / 0MB | 32 |
| Go | `go build -p=1 -o main main.go`，`proc_limit=128`，env `CGO_ENABLED=0`、`GOCACHE=/tmp/gocache`、`GOPATH=/tmp/gopath`、`GOMAXPROCS=2` | `./main`，env `GOMAXPROCS=1` | 1.0× / 1.0× / **+64MB** | 64 |
| Java 17 | `/bin/sh -c "javac -encoding UTF-8 Main.java && jar -J-Djava.io.tmpdir=. cf Main.jar *.class"`（**固定、不插值**），`proc_limit=64` | `java -XX:+UseSerialGC -Xmx{memory_mb}m -cp Main.jar Main` | **2.0× / 2.0× / +64MB** | 64 |
| Python 3 | 无编译（`compile = None`） | `/usr/bin/python3 main.py` | **3.0×** / 1.0× / +64MB | 32 |

有效限额公式（`languages.rs:125`）：

- `time_ms = ceil(题目时限 × time_multiplier) + time_extra_ms`
- `clock_ms = max(time_ms × 2, time_ms + 1000)`
- `memory_bytes = (ceil(题目内存 × memory_multiplier) + memory_extra_mb) × 1 MiB`
- `stack_bytes = min(题目栈上限, memory_bytes)`

**两条来自真实 go-judge 的实测结论**（写死在配置里，不是理论推导）：

1. **Java 必须走固定非插值 `/bin/sh -c`，且 `jar` 加 `-J-Djava.io.tmpdir=.`**：把 `*.class`（含 `Main$Node.class` 这类内部类）打成**单个** `Main.jar` 才能只产生一个 `fileId`；临时目录固定为 `.` 是为了避开跨 tmpfs 的 `copy_file_range` 触发 `EPERM`。该字符串是常量——用户的任何输入都不会进入它。
2. **Go 必须在编译期限并行、运行期限核数**：编译 `-p=1` + `GOMAXPROCS=2` + `proc_limit=128`，运行 `GOMAXPROCS=1`。多核宿主机上 Go 运行时默认按 CPU 数开线程，会瞬间打满沙箱 `proc_limit` 而误判为系统错误。

### 2.2 零卷传输与远端文件生命周期

| 机制 | 实现 |
| --- | --- |
| 小输入 inline | ≤ 1 MiB 直接作为 `MemoryFile` 放进 `/run` 请求，零额外往返 |
| 大输入远端缓存 | > 1 MiB 经 `POST /file` 上传得 `fileId`，进 `RemoteFileCache`（**256 条 / 256 MiB** 上限，SHA-256 作键，按 LRU 淘汰） |
| 单次自愈 | 命中 `go-judge` `File Error` 时删除本地缓存条目并重传一次，避免缓存与沙箱状态漂移 |
| 生命周期 | `RemoteFileGuard` 显式 `cleanup()` 发 `DELETE /file/{id}`；未显式清理时 `Drop` 兜底再删一次，保证异常路径不泄漏 |
| 检查器缓存 | `spj.rs`：`max_capacity = 128`、TTL 1h、`async_eviction_listener` 触发 `DELETE`；停机时显式遍历清理。用 `Arc::into_inner` 只在"无并发克隆"时取回所有权再删，避免误删仍在使用的产物 |

### 2.3 `JudgeCaseMode`：短路与全量

- `fail_fast`：按 `seq` 顺序执行，首个非 AC 立即终止并返回该终态（ACM 常态，省算力）。
- `all_cases`：有界子并发 `Semaphore::new(4.min(max_concurrency))`，跑完全部用例后按**确定性优先级**聚合：`SystemError > RuntimeError > MLE > TLE > WA > PE > AC`（`priority()` 给出 `0..=6`，取最小者）。

---

## 3. 判题协议与状态机

### 3.1 队列语义（`judge.task` → `judge.result`）

- **手动 ack + 背压**：`judge.task` 关闭自动确认。取到消息、解析并校验通过后先 `Semaphore::new(max_concurrency)` 取槽位，再交给 worker；**worker 成功发布 `judge.result` 后才 `ack`**，因此语义是 at-least-once：进程中途崩溃会让消息重投，接收端必须按 `submission_judge_version` 幂等处理终态。
- **毒丸与重试用不同处置**：解析失败或不可恢复的错误 `reject(tag, false)`（丢弃 → DLQ）；`go-judge` 瞬时故障、发布失败、以及停机时仍在途的任务 `reject(tag, true)`（重回队列），并对瞬时故障做**有界重试**，避免无限循环。
- **confirm-ack 发布**：`judge.result` 用 publisher confirm，确认失败即为失败，不假装成功。
- **状态推进**：编译型 `Started(Compiling) → Progress(Judging, 0, total) → 节流 Progress(Judging, passed, total) → Finished`；解释型（`compile = None`，如 Python 3）**直接** `Started(Judging)`，跳过 `Compiling`。`Progress` 节流阈值实测为 **500ms**（`cases.rs:191`、`dispatch.rs:176`）。
- **终态不变量**：`Finished` 的状态必定 `!is_intermediate() && != SubmittedFailed`；`cases` 按 `seq` 升序、`case_id > 0`、`time_ms/memory_kb >= 0`。

### 3.2 `go-judge` 状态映射（修复旧版覆盖缺陷）

先看 `RunResult.status`，**绝不**因 `exit_status != 0` 就把 MLE/TLE 覆盖成 RE：

| `go-judge` 状态 | `JudgeStatus` |
| --- | --- |
| `Time Limit Exceeded` | `TimeLimitExceeded` (1) |
| `Memory Limit Exceeded` | `MemoryLimitExceeded` (2) |
| `Output Limit Exceeded` | `RuntimeError` (3)，并附 `checker_message = "Output limit exceeded"` |
| `Signalled` / `Nonzero Exit Status` | `RuntimeError` (3) |
| `Internal Error` / `File Error` / 未知 | `SystemError` (4) |
| `Accepted` | 进入 `Default` 比较 / SPJ checker / Interactive interactor |

指标换算：`time_ms = result.time / 1_000_000`、`memory_kb = result.memory / 1024`，均 `min(i32::MAX)` 且非负。

### 3.3 三种执行器

- **Default**（`compare.rs:8`）：单遍比较。`\r\n` 归一为 `\n` 后逐字节相等 → `AC`；`remove_end_blank = true` 且按行去尾随空白、去尾部空行后相等 → `AC`；否则空白折叠后 token 序列相等 → `PE`；再否则 → `WA`。
- **SPJ**：用户程序以 `copyOutCached: ["stdout"]` 把输出留在沙箱内（零宿主落盘），随后以 `in` / `out` / `ans` 运行 checker。退出码遵循纯 `testlib.h` 语义：`0 → AC`、`1 → WA`、`2 → PE`、`>= 3` 或信号/超限/内部错误 → `SE`；checker 的 `stderr` 脱敏后截断至 1 KiB 作为 `checker_message`。checker 限额：CPU `max(5s, 用户 CPU × 2)`、clock `max(10s, 用户 CPU × 4)`、内存 512 MiB、`proc_limit = 32`。
- **Interactive**：单次 `/run` 携带 `cmd = [user, interactor]` 与两条 `pipeMapping`（`user_to_interactor`、`interactor_to_user`，均 `proxy: true`，上限 32 MiB）。interactor 的 argv 为 `["./interactor", "in", "tout", "ans"]`、`copyIn = {in, ans}`、`files` 收集 `stderr`——对应标准 `testlib.h` `registerInteraction(argc, argv)` 的 `argv[1]=inf, argv[2]=ouf, argv[3]=ans`。判定优先级：interactor `Nonzero` 且 `exit_status = 1 → WA`、`= 2 → PE`（**压过**用户侧 `SIGPIPE` 或墙钟杀进程）；interactor 异常 → `SE`；interactor 正常退出才回落到用户结果映射。

### 3.4 优雅停机

`main.rs` 用 `watch` 通道协调：收到 SIGTERM/ctrl-c → HTTP server 停止接受新请求 → 通知 consumer 退出循环并**排空在途 worker**（等待已取槽位的判题完成并发布终态）→ 显式清理两级远端缓存（`RemoteFileCache` 与 checker 缓存的 `fileId`）→ 进程退出。

---

## 4. HTTP 可观测、鉴权与安全边界

| 端点 | 行为 |
| --- | --- |
| `GET /health` | 存活探针，返回统一信封 |
| `GET /metrics/system` | `ApiResponse<JudgerMetrics>`：`node_id`、`max_concurrency`、`available_sandbox_permits`、`active_tasks`、`uptime_secs`、`memory_used_mb`、`go_judge_reachable`。`memory_used_mb` 解析 Linux `/proc/self/status` 的 `VmRSS:`（纯安全 Rust，无 `unsafe`，非 Linux 回落 `0.0`）；`go_judge_reachable` 来自 5s 缓存的 `GET /version`（1s 超时）。**绝不**暴露 `go_judge_token` 或 `internal_token` |
| `POST /internal/compile-spj`、`/internal/compile-interactive` | 请求 `{ code, language }`（`deny_unknown_fields`、`code ≤ 65536` 且非空无 NUL、`language` 必须是注册表内 `is_spj = true` 的语言）。鉴权：`X-Internal-Token` 与配置用 `subtle::ConstantTimeEq` 比对 |

鉴权是 **fail-closed** 的三态语义：

1. `JUDGER_INTERNAL_TOKEN` 未配置（`None` 或空）→ **503 Service Unavailable**，永不裸奔执行；
2. 头缺失或不匹配 → **401 AuthUnauthorized**；
3. 匹配 → 200，编译后立即通过 `RemoteFileGuard` 删除临时 `fileId`。

**安全残余边界（NO-GO）**：`.agents/skills/rhenium-security-judge-review/SKILL.md` 明确 `privileged: true` 与开发端口发布属已知风险，**不得**仅凭容器能启动、健康检查通过或文档齐全就批准生产执行不可信代码。步骤八**刻意不改**生产 Compose 的安全开关；go-judge 的最小权限隔离（去 `privileged`、seccomp/capabilities、网络隔离、生产 `-auth-token`）、对抗逃逸测试与预装 7 语言工具链的 `Dockerfile.go-judge` 全部留待 **步骤 8.5**。当前状态：**生产执行不可信代码仍为 NO-GO**。

---

## 5. 验证基线摘要

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `make fmt-check` | 通过 | 归档记录 |
| `CARGO_NET_OFFLINE=true make check`（Clippy + Rust 测试 + 契约 + 前端） | 通过 | 归档记录 |
| OpenSpec | `openspec-check` **28 个主规格 + 11 个归档** 通过 | 本次以快照目录实测（28 / 11） |
| 契约 | 87 paths / 108 operations 未变；schema 226 → 227（`JudgeCaseMode`） | 本次解析已提交 `contracts/openapi.json` 复核 |
| 依赖 | `rhenium-judger` 无 `sqlx` / `redis` / 业务 crate；`backend/` 零新增外部包版本 | 本次读取 `apps/rhenium-judger/Cargo.toml` 复核 |
| 单元与引擎测试 | `tests/judger_engine.rs` 覆盖 7 语言命令、Default/SPJ/Interactive 判定、两种 case 模式、OLE/MLE/TLE/RE/CE/SE、`RemoteFileGuard` 清理、`/metrics/system`、内部端点 503/401/200 | 归档记录 |
| 宿主机全链路 E2E | `rhenium-api` 的 `live_e2e` **1 passed**；真实 `go-judge` 场景 **10/10 PASS**，含 SIGTERM 停机后 `/file` 返回 `{}`（远端文件零泄漏） | Owner 宿主机记录（本地未复跑） |

### 5.1 已知边界

1. **本地未复跑任何 cargo 命令**：按步骤八任务约束，本文的测试与 E2E 数字均为归档/宿主机记录，非本次重新执行的结果。
2. **`go-judge` 生产隔离未完成**：见 §4 的 NO-GO；这是步骤 8.5 的交付物，不是文档可以替代的。
3. **工具链依赖沙箱镜像**：7 语言命令假设 `go-judge` 镜像内存在 `/usr/bin/g++`、`/usr/bin/gcc`、`/usr/bin/rustc`、`/usr/bin/go`、`/usr/bin/python3`、`/usr/bin/java`+`javac`+`jar`。镜像尚未按此预装（步骤 8.5 的 `Dockerfile.go-judge`），本地联调使用的是开发镜像。
4. **`node_id` 与多节点**：配置已支持 `node_id` 与 `judgers: Vec<_>`（监控侧），但当前只部署单节点；多节点调度与节点级负载均衡未实现。
5. **`judge_case_mode` 的下游语义**：`all_cases` 会把全部用例跑完，代价是单次判题耗时上升；是否需要按题目难度自动选择模式，留待后续运营策略决定。
