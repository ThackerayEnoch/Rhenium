# Rhenium 竞赛域（ACM/ICPC 生命周期、题单、排行榜与答疑）设计文档

- **状态日期**：2026-12-11
- **覆盖范围**：步骤五 —— 归档 OpenSpec 变更 `2026-12-11-implement-contest-domain-core`（竞赛大厅与三种报名模式、三级管理角色、赛内题单与限额覆写、标准 ICPC 排行榜、公告与一对一答疑、竞赛图片上传）。
- **衔接前置设计文档**：[`docs/problem-domain-design.md`](problem-domain-design.md)、[`docs/user-domain-group-b-design.md`](user-domain-group-b-design.md)、[`docs/auth-rbac-and-config-design.md`](auth-rbac-and-config-design.md)。
- **对应基线提交**：`d5053be` — `feat(contest,api,infra): implement core contest domain, ACM scoreboard, clarifications, and OpenAPI contracts`（54 个文件，+13225 / -3501）。

> **事实口径**：本文所有模块签名、DTO 字段、SQL 事务行为、路由档位与验证数字均以 `d5053be` 提交快照为准，可用 `git show d5053be:<path>` 复核。

---

## 1. 架构边界与增量定位

### 1.1 步骤四 → 步骤五的增量

| 维度 | 步骤四（`65e90c7`） | 竞赛域（`d5053be`） |
| --- | --- | --- |
| OpenAPI 操作 / schema | 72 / 130 | **97 / 182**（+26 操作，-1 旧 ping） |
| 契约路径数 | 57 | **77** |
| 主规格 / 归档变更 | 20 / 6 | **23 / 7** |
| RBAC 权限码 | 37 | **37（未变）**——竞赛复用既有 `contest:*` |
| 新增错误码 | — | `ContestAccessDenied`(403)、`ContestNotificationNotFound`(404)、`ClarificationNotFound`(404) |
| 新增外部依赖 | `zip` | **零新增**（`rhenium-contest/Cargo.toml` 全部使用既有 workspace 依赖） |

移除项：`GET /api/contest/ping`、`ContestSummaryDto`、`contracts/ts/ContestSummaryDto.ts`，并从 `rhenium-contest` 移除 `ts-rs`——HTTP 契约统一由 `utoipa` 生成。

### 1.2 六大垂直切片

```
backend/crates/rhenium-contest/src/          # 28 个源文件，最大 shared.rs 315 行
├── lib.rs          # 4 个窄 FromRef 路由工厂，无业务 SQL
├── shared.rs       # ContestPhase / ContestAccessMode / ContestStaffRole / check_content_access
│                   #   load_access / lock_access / gated_permission* / 审计 / keyword_pattern
├── contest/        # mod.rs、catalog.rs、management.rs、participants.rs、roster_routes.rs
│                   #   service.rs、validation.rs、views.rs、dto.rs
├── problem/        # mod.rs、service.rs、dto.rs（赛内题单与 contest 级限额覆写）
├── announcement/   # mod.rs、service.rs、dto.rs（contest_notification）
├── clarification/  # mod.rs、reply.rs、service.rs、dto.rs（一对一答疑状态机）
├── rank/           # mod.rs、scoreboard.rs（纯 ICPC 引擎）、service.rs（DB 装载 + 统计）、dto.rs
└── upload/         # mod.rs、service.rs、dto.rs（竞赛图片）
```

`contest/` 是最大切片（9 个文件），进一步按职责拆分：目录查询（`catalog`）、薄 HTTP handler（`management`/`roster_routes`）、SQL 写路径（`service`/`participants`）、视图投影（`views`）、校验（`validation`）、DTO（`dto`）。

硬边界：**零横向领域依赖**——`rhenium-contest` 只依赖 `rhenium-core` / `rhenium-infra` / `rhenium-auth` 与 workspace 库，不依赖 `rhenium-user` 或 `rhenium-problem`；受保护竞赛口令复用 `rhenium_auth::{hash_password, verify_password}`，不自行实现密码学。

### 1.3 四个路由工厂的窄子状态边界

| 工厂 | 需要的 `FromRef` 子状态 | 挂载点与档位 |
| --- | --- | --- |
| `contest_optional_routes<S>()` | `PgPool`、`CacheClient` | `/api`，`optional_auth`（大厅、概览、题单、题面、公告、排行） |
| `contest_authenticated_routes<S>()` | `PgPool`、`CacheClient` | `/api`，`authenticated`（报名、答疑读写） |
| `admin_routes<S>()` | `PgPool`、`CacheClient` | `/api/admin`，`authenticated`（后台读、创建、更新、参赛者、协作者、公告、答疑状态、统计） |
| `upload_authenticated_routes<S>()` | `PgPool`、`StoragePaths` | `/api`，`authenticated_uploads`（`/admin/uploads/contest`，10 MiB 档位复用） |

竞赛表共 8 张（`contest`、`contest_problem`、`contest_user`、`contest_language`、`contest_collaborator`、`contest_notification`、`contest_clarification_thread`、`contest_clarification_message`），另有对 `problem`、`language`、`problem_language`、`user_account`、`user_role`/`role`、`submission` 的只读联表与对 `operation_log` 的追加写。

### 1.4 关键符号锚点

| 符号 | 位置（`backend/crates/rhenium-contest/src/`） | 作用 |
| --- | --- | --- |
| `ContestPhase::at` | `shared.rs:19` | 由 `start_time`/`end_time` 推导 `upcoming`/`running`/`ended` |
| `ContestStaffRole::resolve` | `shared.rs:74` | 把"权限 + 创建者 + 协作者行"解析成四级身份 |
| `check_content_access` | `shared.rs:123` | End-User Content Guard 单一判定入口 |
| `load_access` / `lock_access` | `shared.rs:202` / `shared.rs:221` | 只读装载 / `FOR UPDATE` 装载（锁后重读花名册） |
| `gated_contest_admin_read` / `_write` | `contest/mod.rs:78` / `contest/mod.rs:85` | 在 `PgPool` 提取前拦截后台读/`users/resolve` |
| `keyword_pattern` | `shared.rs:292` | `\`、`%`、`_` 转义，防 `ILIKE` 通配符注入 |
| `compute_acm_scoreboard` | `rank/scoreboard.rs:16` | 纯 ICPC 计分引擎（无 I/O） |
| `rank::service::rank` | `rank/service.rs:21` | Guard → `get_or_load` 的顺序实现 |
| `RedisKey::ContestRank` TTL | `rhenium-infra/src/cache/keys.rs:161` | 固定 15s |

---

## 2. 核心架构决策汇总表

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| 永久禁止删除竞赛 | 不挂载 `DELETE /api/admin/contests/{id}`；下架只能 `is_visible = false`。测试对 `sysadmin` 发 `DELETE` 断言 **405 METHOD_NOT_ALLOWED** | 竞赛是提交、排行榜、答疑、公告的宿主，物理删除会让历史提交失去归属；405 而非 404 明确表达"路由不存在"而不是"资源不存在"，也让误加删除端点在测试中立刻暴露 |
| End-User Contest Content Guard | `check_content_access(visible, mode, phase, staff, authenticated, enrolled)` 单一纯函数：隐藏竞赛给非工作人员 **404**；工作人员/`contest:view:all` 直接放行（含赛前预览）；`public` 且在 `ended` 期任何人可只读回顾；其余情况依次判 401 → 未报名 403 `ContestAccessDenied` → 未开始 403 `ContestNotStarted` | 把"可见性 × 报名 × 阶段 × 身份"四维矩阵压成一条有序判定，避免每个 handler 各写一遍；返回 404 而非 403 是为了不泄露隐藏竞赛的存在；顺序上先判"是否工作人员"再判阶段，保证赛前预览不被 `ContestNotStarted` 误伤 |
| 三级管理角色 + 后台防学生越权 | `ContestStaffRole::{FullManage, Collaborator, Viewer, None}`：`:all` 或"创建者 + `contest:update`"为 FullManage；`contest_collaborator` 行存在为 Collaborator；仅 `contest:view:all` 为 Viewer。后台读路由与 `POST /users/resolve` 用自写中间件 `gated_contest_admin_read/write` 在**提取 `PgPool` 之前**拦截 | 普通参赛者天然持有 `contest:view`，若后台读只校验该权限则任何人都能读后台列表、并用 `users/resolve` 枚举学号 PII。自写门只读请求扩展里的 `AuthSession`，不触发数据库连接，因此拒绝时**零数据库开销**（测试以 `pool_extractions == 0` 断言） |
| 赛内题单编排与限额覆写 | `contest_problem.display_seq` 必须连续 `0..N-1`；题面投影用 `COALESCE(cp.*, p.*)` 取竞赛级限额；保存时校验 `problem_language ∩ contest_language` 非空；更新时对旧∪新 `problem_id` 集合逐键失效 `ContestProblemLimits` | 赛内时限/内存覆写是 OJ 的核心差异化能力，但绝不能污染全局题目缓存；用 `(contest_id, problem_id)` 隔离键 + 精准失效，既避免整片缓存清空，也避免"赛内改了时限但判题机读旧值"。语言交集校验保证"题目支持的语言"与"竞赛允许的语言"至少有一个可用，否则参赛者根本无法提交 |
| 标准 ICPC 排行榜 | 纯函数 `compute_acm_scoreboard(start, end, problems, participants, submissions, excluded)`：只取窗口内提交、忽略 `CompileError`/`SystemError`/`Cancelled`/`SubmittedFailed`/中间态、首次 AC 记 `floor(minutes)` 且累加 `wrong_tries * 20`、AC 后同题提交忽略、排序 `solved DESC, penalty ASC, last_ac_at ASC, user_id ASC`、`hide_admin_in_rank` 同时排除榜单行与 First Blood | 惩罚规则必须与 ICPC 一致且**编译错误不计罚时**（旧实现会罚）；把引擎做成无 I/O 纯函数后，"WA 20 分钟 / CE 0 分钟 / AC 后不再计"等边界全部可离线穷举测试；排序键包含 `user_id` 保证同分稳定排序。`hide_admin_in_rank` 要同时作用于榜单与一血，否则工作人员仍会"隐形抢一血" |
| 答疑状态机与双端未读 | 参赛者仅 `running` 期可创建/追问且仅见自己的线程（否则 404 `ClarificationNotFound`）；工作人员 `open` 期间不受阶段限制回复（可应对重排期）；状态 `0 待回复 / 1 已回复 / 2 已关闭`，关闭后任何人回复得 400；本人打开线程清零 `user_unread_count`，工作人员打开清零 `admin_unread_count`，`Viewer` 只读不清零 | 一对一答疑是敏感通道，非本人必须 404（不能用 403 泄露线程存在）；未读计数分侧维护才能让"谁欠谁一条回复"可查；工作人员回复不受阶段限制是为了处理改期/延期，而参赛者必须在赛内提问才公平 |
| 缓存与安全收口 | `RedisKey::ContestRank` 固定 15s TTL + `CacheClient::get_or_load` Singleflight；**先做 Content Guard 再进缓存**；竞赛口令用 Argon2id；隐藏题不暴露 `spj_code`/`compile_command`；`operation_log` 与业务写同事务 | 15s 让榜单"准实时"且把并发重建压成一次；Guard 在缓存之前，401/403/404 不会被包成 500；口令哈希绝不出现在任何 DTO；题面投影沿用题目域的"公开视图无 SPJ 字段"边界 |

---

## 3. 26 条 REST 接口清单

| # | 工厂 / 档位 | Method | Path | 路由门 | 服务层守卫 |
| --- | --- | --- | --- | --- | --- |
| 1 | optional | GET | `/api/contests` | — | 大厅只列可见 `public`/`protected`，或本人已报名/创建/协作/`contest:view:all`；`?joined=true` 无会话 → 401 |
| 2 | optional | GET | `/api/contests/{id}` | — | 隐藏 → 404；`private` 未受邀 → 403；未报名 `protected` 掩码 `description`、`languages` 为空 |
| 3 | optional | GET | `/api/contests/{id}/problems` | — | Content Guard |
| 4 | optional | GET | `/api/contests/{id}/problems/{seq}` | — | Content Guard + `COALESCE` 限额 + 语言交集 |
| 5 | optional | GET | `/api/contests/{id}/announcements` | — | Content Guard |
| 6 | optional | GET | `/api/contests/{id}/rank` | — | Content Guard → 15s Singleflight |
| 7 | authenticated | POST | `/api/contests/{id}/join` | — | 结束 403 / `private` 403 / 口令错 403 / 重复 409 |
| 8 | authenticated | GET | `/api/contests/{id}/clarifications` | — | 本人线程；工作人员/`view:all` 可见全部 |
| 9 | authenticated | POST | `/api/contests/{id}/clarifications` | — | 已报名且 `running` |
| 10 | authenticated | GET | `/api/contests/{id}/clarifications/{thread_id}` | — | 非本人非工作人员 → 404；按侧清零未读 |
| 11 | authenticated | POST | `/api/contests/{id}/clarifications/{thread_id}/messages` | — | 关闭 → 400；工作人员随时、参赛者限 `running` |
| 12 | admin | GET | `/api/admin/contests` | `gated_contest_admin_read` | `FullManage`/`Collaborator`/`Viewer` |
| 13 | admin | POST | `/api/admin/contests` | `contest:create` | 校验通过后建竞赛 + 题单 + 语言 |
| 14 | admin | GET | `/api/admin/contests/{id}` | `gated_contest_admin_read` | `FullManage`/`Collaborator`/`Viewer` |
| 15 | admin | PUT | `/api/admin/contests/{id}` | 前缀 `contest:update` | **仅 FullManage** |
| 16 | admin | POST | `/api/admin/contests/users/resolve` | `gated_contest_admin_write` | `contest:create` 或前缀 `contest:update` |
| 17 | admin | GET | `/api/admin/contests/{id}/participants` | `gated_contest_admin_read` | `FullManage`/`Collaborator`/`Viewer` |
| 18 | admin | POST | `/api/admin/contests/{id}/participants` | 前缀 `contest:update` | `FullManage` 或 `Collaborator` |
| 19 | admin | DELETE | `/api/admin/contests/{id}/participants/{user_id}` | 前缀 `contest:update` | 同上 |
| 20 | admin | PUT | `/api/admin/contests/{id}/collaborators` | 前缀 `contest:update` | **仅 FullManage** |
| 21 | admin | POST | `/api/admin/contests/{id}/announcements` | 前缀 `contest:update` | `FullManage` 或 `Collaborator` |
| 22 | admin | PUT | `/api/admin/contests/{id}/announcements/{announcement_id}` | 前缀 `contest:update` | 同上；缺失 → 404 `ContestNotificationNotFound` |
| 23 | admin | DELETE | `/api/admin/contests/{id}/announcements/{announcement_id}` | 前缀 `contest:update` | 同上 |
| 24 | admin | PUT | `/api/admin/contests/{id}/clarifications/{thread_id}/status` | 前缀 `contest:update` | `FullManage` 或 `Collaborator`，`0..=2` |
| 25 | admin | GET | `/api/admin/contests/{id}/statistics` | `gated_contest_admin_read` | `FullManage`/`Collaborator`/`Viewer` |
| 26 | upload | POST | `/api/admin/uploads/contest` | 路由级 `allow_contest_image_upload`（`contest:create` 或前缀 `contest:update`，在提取 `PgPool` 前拦截，见 `upload/mod.rs:28`） | UUID 落盘 + 审计，审计失败删孤儿文件 |

`DELETE /api/admin/contests/{id}` **不在任何工厂中**（契约与测试双重确认 405）。

### 3.1 数据表归属

| 表 | 写入归属 | 读取方 |
| --- | --- | --- |
| `contest` | `contest::service`（`create`/`update`；无删除） | 大厅、概览、后台、题单 |
| `contest_problem` | `contest::service`（`create`/`update` 经 `insert_lineup`，题单与限额覆写） | 赛内题单/题面、排行榜、统计 |
| `contest_user` | `contest::service`（`join` 报名、`create` 建初始花名册）、`contest::participants`（`add`/`remove` 增删，经 `roster_routes` 路由） | 可见性判定、排行榜、统计 |
| `contest_language` | `contest::service`（`create`/`update`） | 赛内题面语言交集 |
| `contest_collaborator` | `contest::participants::replace_collaborators`（经 `roster_routes` 路由，仅 FullManage） | 三级角色判定 |
| `contest_notification` | `announcement::service` | 参赛者公告列表、后台 CRUD |
| `contest_clarification_thread` / `_message` | `clarification::{service,reply}` | 双端答疑视图 |
| `operation_log` | 全部管理写路径（同事务追加） | 本域只写；全仓暂无 `operation_log` 读取端点（`rhenium-user::security` 的 `/api/admin/login-logs` 读的是 `login_log` 登录审计表，不是本表） |
| `problem` / `problem_language` / `language` / `submission` / `user_*` | **只读** | 题面、语言交集、排行榜、用户解析 |

---

## 4. 核心机制流程图

### 4.1 End-User Contest Content Guard 判定顺序

```mermaid
flowchart TD
    Start["参赛者请求 题单 / 题面 / 公告 / 排行"] --> Load["load_access：读 contest + enrolled + collaborator"]
    Load --> Hidden{"is_visible 为 false 且非工作人员"}
    Hidden -->|"是"| E404["404 ContestNotFound"]
    Hidden -->|"否"| Staff{"FullManage / Collaborator / Viewer"}
    Staff -->|"是"| OK["放行（含赛前预览）"]
    Staff -->|"否"| PubEnded{"access_mode = public 且 phase = ended"}
    PubEnded -->|"是"| OK
    PubEnded -->|"否"| Anon{"有登录会话?"}
    Anon -->|"否"| E401["401 AuthUnauthorized"]
    Anon -->|"是"| Enrolled{"在 contest_user 中?"}
    Enrolled -->|"否"| E403["403 ContestAccessDenied"]
    Enrolled -->|"是"| Phase{"phase = upcoming?"}
    Phase -->|"是"| E403b["403 ContestNotStarted"]
    Phase -->|"否"| OK
```

### 4.2 一对一答疑状态机（含双端未读）

```mermaid
stateDiagram-v2
    [*] --> Open: 参赛者创建（running 期，admin_unread +1）
    Open --> Answered: 工作人员回复（is_from_admin，user_unread +1）
    Answered --> Open: 参赛者追问（running 期，admin_unread +1）
    Answered --> Closed: 工作人员关闭（status = 2）
    Open --> Closed: 工作人员关闭（status = 2）
    Closed --> Open: 工作人员重新打开（status = 0）
    Closed --> [*]: 关闭后任何回复被拒（400 BadRequest）

    note right of Open
        参赛者查看本人线程：user_unread = 0
        工作人员查看：admin_unread = 0
        Viewer 只读：不清零任何侧
    end note
```

---

## 5. 安全防线与门禁基线

### 5.1 关键防线

- **后台读路由的 PII 防护**：`gated_contest_admin_read` / `gated_contest_admin_write` 是自写中间件，只读请求扩展中的 `AuthSession`，在 `PgPool` 提取之前就拒绝。回归测试对 **匿名 7 条**（401）与 **普通用户 15 条**（403）逐条断言 `pool_extractions == 0`，覆盖后台列表/详情/参赛者/统计/`users/resolve` 以及全部写路由与上传路由。
- **`users/resolve` 的枚举防护**：普通学生虽持有 `contest:view`，仍不能在后台按 `username`/`student_no` 批量解析用户。
- **SQL 关键字转义**：`keyword_pattern` 统一转义 `\`、`%`、`_`，并由 `catalog_query_uses_postgres_escape_string_with_two_backslashes` 单测锁定"SQL 里写两个反斜杠"的 PG 字面量形态，防止 `ILIKE` 被通配符注入。
- **口令与题面脱敏**：`contest.password_hash` 不出现在任何 DTO；赛内题面投影不含 `spj_code`/`spj_language`/`compile_command`。
- **删除防护**：`DELETE /api/admin/contests/{id}` 对 `sysadmin` 也返回 405，并由契约断言路由不存在。
- **缓存不掩盖鉴权**：`rank` 先 `access.content(...)` 再 `get_or_load`，保证 401/403/404 不会被写成 500 或缓存成公开数据。

### 5.2 已通过门禁

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `cargo test --workspace --locked` | **229 passed / 0 failed / 5 ignored** | 本次在 `git archive d5053be` 纯净副本离线复跑确认 |
| 契约侧 ts-rs 导出测试 | 5 个 `#[ts(export)]` 类型（`make check` 中由 `verify-contracts.sh` 追加复跑） | 快照实际含 5 个导出类型 |
| `make fmt-check` | 通过 | 同一副本 `cargo fmt --all -- --check` 通过 |
| 契约一致性 | `./scripts/verify-contracts.sh` 6/6 零漂移 | 归档验收记录 |
| 前端 | `vp check` 通过、`vp test` 1/1 | 归档验收记录 |
| OpenAPI | **77 paths / 97 operations / 182 schemas / 0 悬空 `$ref` / 0 无类型 schema**；`/api/contest/ping` 已移除 | 本次解析已提交 `contracts/openapi.json` 复核 |
| Clippy / deny / audit | workspace `--all-targets --all-features -D warnings` 通过；`cargo deny check all` 与 `cargo audit` 0 漏洞（advisory 快照 `35cac1c5...f1f3d`） | 归档验收记录 |
| OpenSpec | `make openspec-validate` **23/23**、`make openspec-archived` **7/7** | 快照含 23 个主规格与 7 个归档目录 |

> 说明：`cargo test --workspace --locked` 的 229 条与 `make check` 记录值一致；`make check` 还会经 `verify-contracts.sh` 追加运行 5 个 ts-rs 导出测试，两次数字不矛盾。

### 5.3 已知边界

1. **5 条 `#[ignore]` 实库集成测试**：仍为 `rhenium-user` 的 `sysadmin_lock_tests.rs`，需一次性 `DATABASE_URL`；竞赛域未新增 live-DB 测试。
2. **未运行实时 PG / Redis 联调**：本阶段为离线单测 + 真实临时目录文件 I/O + `oneshot` 路由测试；排行榜的 SQL 装载、答疑 SQL 状态迁移依赖归档验收环境。
3. **排行榜是"读时计算"**：15s 缓存内为快照，不做增量更新；超大赛事的首次计算成本随窗口内提交数线性增长，尚未做分页/增量优化。
4. **后续判题域衔接点**：`rhenium-judge`/`rhenium-submission` 写入提交时需带 `contest_id`，排行榜与统计才能取到窗口内数据；赛内限额读取应走 `RedisKey::ContestProblemLimits { cid, pid }`，全局题目缓存不得承载赛内覆写。
5. **既有基础设施债不归属本域**：`go-judge` `privileged: true` 与开发栈 `5050:5050`、`rhenium-judger` `/internal/compile-*` 未鉴权、`JudgeTaskMessage` 仍在 OpenAPI schema——均为前序阶段遗留，本阶段未触碰。
