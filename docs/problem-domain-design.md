# Rhenium 题目域（核心题库、测试点、标签与语言）设计文档

- **状态日期**：2026-12-11
- **覆盖范围**：步骤四 Group A —— 归档 OpenSpec 变更 `2026-12-11-implement-problem-domain-core`（题面/题单、可见性与防泄题锁、测试点本地磁盘多通道读写、ZIP 批量导入、标签与语言目录、RBAC `:all` 分级权限、测试点归档独立 Body Limit）。
- **衔接前置设计文档**：[`docs/user-domain-group-b-design.md`](user-domain-group-b-design.md)、[`docs/user-domain-design.md`](user-domain-design.md)、[`docs/auth-rbac-and-config-design.md`](auth-rbac-and-config-design.md)。
- **对应基线提交**：`65e90c7` — `feat(problem,auth,api): implement core problem catalog, testcases, tags, languages, and RBAC :all scopes`（59 个文件，+11251 / -2849）。

> **事实口径**：本文所有模块签名、DTO 字段、SQL 事务行为、路由档位与验证数字均以 `65e90c7` 提交快照为准，可用 `git show 65e90c7:<path>` 复核。文中不含步骤四 Group B（第三方判题机导入）与后续竞赛/判题域的未提交内容。

---

## 1. 架构边界与增量定位

### 1.1 步骤三 Group B → 步骤四 Group A 的增量

| 维度 | Group B（`1ad723b`） | 题目域 Group A（`65e90c7`） |
| --- | --- | --- |
| OpenAPI 操作 / schema | 51 / 101 | **72 / 130**（+22 操作，-1 旧 ping） |
| 契约路径数 | 43 | **57** |
| 路由档位 | 5 | **6**（新增 `authenticated_testcase_uploads`） |
| RBAC 权限码 | 34 | **37**（新增 3 个 `:all` 作用域） |
| 新增错误码 | — | `ProblemAlreadyExists`(409)、`TagNotFound`(404)、`TagAlreadyExists`(409) |
| 新增依赖 | — | `zip = "=9.0.5"`（`default-features = false`, `deflate`，纯 Rust） |
| `rhenium-problem` | 仅 `/api/problem/ping` 占位 | 完整核心题库域，**22 个操作** |

移除项：`GET /api/problem/ping`、`ProblemSummaryDto`、`contracts/ts/ProblemSummaryDto.ts`，并从 `rhenium-problem` 移除 `ts-rs` 依赖——HTTP 契约统一由 `utoipa` → `openapi.json` → `schema.d.ts` 单向生成。

### 1.2 垂直切片与"薄路由 + 厚服务"拆分

```
backend/crates/rhenium-problem/src/
├── lib.rs            # 仅 5 个路由工厂，无业务 SQL
├── shared.rs         # gated_permission / gated_permission_prefix / record_admin_operation / 校验助手
├── language/         # mod.rs、service.rs、dto.rs（只读语言目录，隐藏 compile_command）
├── tag/              # mod.rs、service.rs、dto.rs（标签目录 CRUD）
├── problem/          # mod.rs（136）、service.rs（304）、catalog.rs（247）、dto.rs（146）
├── testcase/         # mod.rs（72）、service.rs（158）、service_helpers.rs（288）
│                     #   read_handlers.rs（134）、mutation_handlers.rs（239）、archive_handlers.rs（286）、dto.rs（100）
└── upload/           # mod.rs、service.rs、dto.rs（题面图片上传）
```

`testcase/` 是全仓最复杂的切片，按职责进一步拆成 4 个 handler 文件 + 1 个纯逻辑 service + 1 个文件系统助手；**全 crate 最大文件 304 行**（`problem/service.rs`），没有任何文件因膨胀而难以 review。

关键边界：**`rhenium-problem` 零依赖 `rhenium-user`**。审计写入使用本 crate 自己的 `shared::record_admin_operation`（落 `operation_log` 表），不 import 用户域任何模块；题面图片复用既有通用 `GET /api/uploads/{category}/{filename}`（`UploadCategory::Problem`）。

### 1.3 五个路由工厂的窄子状态边界

| 工厂 | 需要的 `FromRef` 子状态 | 挂载点与档位 |
| --- | --- | --- |
| `public_routes<S>()` | `PgPool`、`CacheClient` | `/api`，`public`（`/languages`、`/tags`） |
| `problem_optional_routes<S>()` | `PgPool` | `/api`，`optional_auth`（`/problems`、`/problems/{id}`） |
| `admin_routes<S>()` | `PgPool`、`StoragePaths` | `/api/admin`，`authenticated`（标签 CRUD、题目管理、测试点读写） |
| `upload_authenticated_routes<S>()` | `PgPool`、`StoragePaths` | `/api`，`authenticated_uploads`（`/admin/uploads/problem`） |
| `testcase_upload_routes<S>()` | `PgPool`、`StoragePaths` | `/api`，`authenticated_testcase_uploads`（ZIP 批量上传、单测试点多文件替换） |

注意 `admin_routes` **不需要 `CacheClient`**——题目管理路径不读缓存（缓存只服务公开语言/标签目录）；这条窄边界让主入口的装配意图一目了然。

### 1.4 编译期防泄漏边界

| 视图 | DTO | 字段边界 | 出口 |
| --- | --- | --- | --- |
| 公开题面 | `ProblemDetailDto` | 题面、样例、限制、`judge_mode`、`judge_version`、统计、`languages`、`tags`；**无** `spj_code` / `spj_language` / `created_by` | `GET /api/problems/{id}` |
| 后台题面 | `AdminProblemDetailDto` | `#[serde(flatten)] ProblemDetailDto` + `spj_code`、`spj_language`、`created_by`、`updated_by`、`language_ids`、`testcase_count` | `GET /api/admin/problems/{id}` |
| 语言目录 | `LanguageDto` | `id`、`name`、`description`、`starter_code`、`is_spj`、`sort_order`；**不含 `compile_command`** | `GET /api/languages`，并被公开/后台题面以 `languages` 内嵌 |

三者不是运行时裁剪关系：`ProblemDetailDto` 根本没有 SPJ 字段，`LanguageDto` 根本没有编译命令字段，因此"忘记过滤"在类型层面不可能发生；`compile_command` 的 SQL 里也从未 `SELECT` 过。

---

## 2. 核心架构决策汇总表

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| 永久禁删题目 | 不提供 `DELETE /api/admin/problems/{id}`（契约中确认不存在），下架只能 `visibility = 2`；未授权访问隐藏题详情返回 **403 `ProblemHidden`** 而非 404 | 提交、榜单、比赛题单都强引用题目，物理删除会破坏判题历史；用 403 而非 404 是因为"题存在但你看不到"需要在日志/前端上有可区分的语义（隐藏题不是不存在）。删除接口缺席由 `oneshot` 路由测试兜底，防止后续误加 |
| 进行中比赛防泄题锁 | `PUT /api/admin/problems/{id}` 在 `FOR UPDATE` 事务内，仅当 `visibility 2 → 1` 时检查 `contest_problem` 与 `contest.is_visible = TRUE AND end_time > NOW()`，命中则整体回滚并返回 403 `ProblemLockedByActiveContest` | 隐藏题被"临时公开"是泄题的最短路径；锁只拦"转为公开"这一动作，**不拦**题面/限制/SPJ/测试点修改，因此赛中修数据不受影响，修完仍会递增 `judge_version` 触发判题机重取 |
| 测试点字节绝不进 Redis | 文件只落 `<data_dir>/judge/testcase/problem_<id>/`；Redis 只放 `ProblemJudgeInfo` / `ProblemTestcaseInfo` 等**元信息**；`problem.judge_version` 在写事务内自增 | 测试点动辄数十 MB，进缓存会打爆内存并产生"缓存里有旧版本"的一致性问题；用单调版本号让下游按版本自然失效，比"写完删缓存"更可靠（删缓存失败也不会读到旧数据） |
| 大测试点多通道体验 | 读：64 KiB UTF-8 安全截断预览 + `ReaderStream` 原文件流式下载 + 整题 ZIP 导出；写：1 MiB JSON 文本 CRUD 与 Multipart/ZIP 分流；1 MiB 与 100 MiB 各走独立档位 | 让"看一小段"和"拉全量"都不难受：预览永不整文件读入内存，下载/导出走流式；写入按数据量分流，避免把 100 MiB 归档塞进 JSON 端点 |
| ZIP 纵深防御 + RAII 补偿 | `zip 9.0.5`（仅 `deflate`，纯 Rust）；`validate_header_consistency()` 自检；**禁用 `ZipArchive::extract()`**；拒绝加密/符号链接/路径穿越/绝对路径/超过 1000 条目/未配对 `.in`+`.out`；用 `Read::take` 统计**实测解压字节**拦截 Zip Bomb；先解到 staging，`StagedFileChanges` 在 `Drop` 中恢复硬链接备份并清理 stage | 不使用库的 `extract()` 是因为它会信任条目路径与声明大小；自写解包 + 实际字节计数才能防"头部声明 1 KB、实际 1 GB"；文件系统不在事务里，因此用 RAII 兜底：事务失败或 async 任务被取消时，`Drop` 仍会把旧文件恢复、新文件删除 |
| RBAC `:all` 分级（34 → 37） | 新增 `problem:update:all`、`problem:testcase:manage:all`、`contest:update:all`；`admin` 三者全得而 `problem_editor` 得前两者、`teacher` 一个都不给、`collaborator` 移除 `problem:update` 仅只读 | 旧模型只有 `problem:update`，导致教师能改他人题目、协作者能改题目。`:all` 把"能改"与"能改所有"分开；路由层用**前缀中间件**做"是否有该类权限"的门，服务层再用 `require_owner_or_permission` 判"是不是自己的"，两道门缺一不可 |
| 三级 Body Limit | 标准 JSON 2 MiB / 图片上传 `max_image_bytes + 256 KiB`（默认 10 MiB）/ 测试点归档 `max_testcase_archive_bytes + 256 KiB`（默认 100 MiB） | 三个量级差 50 倍，用单一全局限制只能二选一：要么打死上传，要么放开 JSON DoS 风险。按档位施加后，每类端点只承担自己需要的风险面 |

---

## 3. 核心流程

### 3.1 六档路由与三级 Body Limit 装配

```mermaid
flowchart TD
    API["rhenium-api build_router"] --> GOV["apply_http_governance_without_body_limit<br/>request_id + CORS + TraceLayer + 超时/500 诊断"]
    GOV --> L{"按档位施加 Body Limit"}

    L -->|"http.max_body_bytes 默认 2 MiB"| PUB["public 档<br/>/languages、/tags、/notices、/system/config、/uploads 读"]
    L -->|"2 MiB"| OPT["optional_auth 档<br/>/problems、/problems/{id}、/issues"]
    L -->|"2 MiB"| AUTH["authenticated 档<br/>/api/admin/{tags,problems,testcases 读写}<br/>/api/users/me*、/api/admin 其余、/api/submission"]
    L -->|"max_image_bytes + 256 KiB 默认 10 MiB"| IMG["authenticated_uploads 档<br/>/admin/uploads/problem、头像与站点图"]
    L -->|"max_testcase_archive_bytes + 256 KiB 默认 100 MiB"| ZIP["authenticated_testcase_uploads 档<br/>testcases/upload、testcases/{case_id}/files"]
    L -->|"2 MiB"| MON["admin_monitor 档<br/>/api/admin/monitor → monitor:view"]

    ZIP --> Z1["require_auth_middleware"]
    IMG --> I1["require_auth_middleware"]
    AUTH --> A1["require_auth_middleware"]
```

实现要点：

- `RouteTiers<S>` 扩展为 6 个字段（`public` / `optional_auth` / `authenticated` / `authenticated_uploads` / `authenticated_testcase_uploads` / `admin_monitor`），每个 `Option` 档位在挂中间件前都先判 `has_routes()`。
- 限额来自 `StoragePaths::with_config(&config.storage)?` 暴露的 `max_image_bytes()` 与 `max_testcase_archive_bytes()`，各加 256 KiB multipart/字段头余量。
- 超限仍返回 413：治理层只把响应体改写成统一 JSON 信封，不改状态码。

### 3.2 测试点 ZIP 批量上传 / 单点更新的安全闭环

```mermaid
flowchart TD
    Req["POST testcases/upload 或 PUT testcases/{case_id}/files"] --> Auth["require_auth_middleware（档位层）"]
    Auth --> Route["路由级 require_permission_prefix<br/>problem:testcase:manage"]
    Route --> Owner["服务层 require_owner_or_permission<br/>problem:testcase:manage:all 或本人题目"]
    Owner --> Size{"请求体超过归档限额?"}
    Size -->|"是"| E413["413 统一信封"]
    Size -->|"否"| Open["ZipArchive::new + validate_header_consistency<br/>拒绝加密/符号链接/穿越/绝对路径/超 1000 条目"]
    Open --> Pair["README 目录忽略 + 单层包目录剥离<br/>严格 .in/.out 同 stem 配对"]
    Pair --> Bomb["逐条 Read::take 统计实测解压字节<br/>累计超 max_testcase_uncompressed_bytes 即中止"]
    Bomb -->|"超限/不配对"| E400["400 ProblemTestcaseInvalid（不落库、不动现有文件）"]
    Bomb --> Stage["写入 staging 目录 tc_uuid/"]
    Stage --> Txn["事务：SELECT problem FOR UPDATE<br/>写 problem_case（replace 或 append）<br/>judge_version = judge_version + 1<br/>写 operation_log"]
    Txn -->|"失败"| RAII["StagedFileChanges::drop<br/>硬链接备份还原 + 删除新文件 + 清 staging"]
    Txn -->|"成功"| Install["install 到 problem_id 目录<br/>disarm 后按需清理被替换的旧文件"]
    Install --> Resp["200 / 201"]
```

安全不变量：

- **前置失败零副作用**：限额、ZIP 结构、配对、解压总量全部在 staging 阶段判定，任何一项失败都不会触碰 `problem_case` 与线上测试点文件。
- **不信任 ZIP 头部**：`Read::take(remaining + 1)` 逐条读取并累计**真实**解压字节，超过阈值立即中止——头部声明大小完全不可信。
- **事务与文件分离的补偿**：数据库写失败时 `StagedFileChanges` 的 `Drop` 会按安装顺序逆序还原（有备份的 `rename` 回去，无备份的删除），即使 async 任务在 `.await` 点被取消也能兜底。
- **版本自增与审计同事务**：`judge_version + 1` 与 `operation_log` 和业务写在同一事务，保证"文件变了但版本没变"不可能发生。

---

## 4. 22 条接口全景矩阵

题目域共 **22 个操作 / 15 条路径**（同一路径上的 GET+POST、GET+PUT、PUT+DELETE、GET+PUT+DELETE 分别计为多个操作）。"档位"中 `auth` = `authenticated`，`img` = `authenticated_uploads`，`zip` = `authenticated_testcase_uploads`。

| # | 档位 | 方法 | 路径 | 权限 / 守卫 | 事务、缓存与审计 |
| --- | --- | --- | --- | --- | --- |
| 1 | public | GET | `/api/languages` | 无 | `RedisKey::AllLanguages` 缓存；SQL 与 DTO 均不含 `compile_command` |
| 2 | public | GET | `/api/tags` | 无 | 仅 `is_enabled`；可选转义 `keyword` |
| 3 | optional_auth | GET | `/api/problems` | `OptionalUser`；无 `problem:view:all` 时强制 `visibility = 1` | 只读分页；`problem_statistics` 左联 + 标签聚合 |
| 4 | optional_auth | GET | `/api/problems/{id}` | `OptionalUser`；隐藏题且无 `problem:view:all` → 403 `ProblemHidden` | 只读；返回 `ProblemDetailDto`（无 SPJ 字段） |
| 5 | auth | GET | `/api/admin/tags` | `tag:manage` | 只读（含 `is_enabled`） |
| 6 | auth | POST | `/api/admin/tags` | `tag:manage` | 事务 + `operation_log`；重名 → 409 `TagAlreadyExists` |
| 7 | auth | PUT | `/api/admin/tags/{id}` | `tag:manage` | 同上；缺失 → 404 `TagNotFound` |
| 8 | auth | DELETE | `/api/admin/tags/{id}` | `tag:manage` | 同事务清理 `problem_tag` + `issue_tag` + `tag` + `operation_log` |
| 9 | auth | GET | `/api/admin/problems` | `problem:view:all` | 只读；支持 `created_by` 等过滤 |
| 10 | auth | GET | `/api/admin/problems/{id}` | `problem:view:all` | 只读；返回 `AdminProblemDetailDto`（含 SPJ 与 `testcase_count`） |
| 11 | auth | POST | `/api/admin/problems` | `problem:create` | 单事务：`problem` + `problem_statistics` + `problem_tag` + `problem_language` + `operation_log`；`judge_version = 1` |
| 12 | auth | PUT | `/api/admin/problems/{id}` | 路由前缀 `problem:update` + 服务层本人或 `problem:update:all` | `FOR UPDATE` → 防泄题锁 → 条件 `judge_version + 1` → 重建关联 + `operation_log` |
| 13 | auth | GET | `/api/admin/problems/{id}/testcases` | 前缀 `problem:testcase:manage` + 本人或 `problem:testcase:manage:all` | 只读；元信息 + 字节大小 |
| 14 | auth | GET | `/api/admin/problems/{id}/testcases/{case_id}` | 同上 | 读盘上限 `64 KiB + 4`；精确大小 + UTF-8 安全截断 + `truncated` 标记 |
| 15 | auth | GET | `/api/admin/problems/{id}/testcases/{case_id}/download` | 同上 | 流式原文件；`application/octet-stream` + `attachment` + `nosniff` |
| 16 | auth | GET | `/api/admin/problems/{id}/testcases/export` | 同上 | 内存 ZIP（`Deflated`）；无测试点 → 404 `ProblemTestcaseMissing` |
| 17 | auth | POST | `/api/admin/problems/{id}/testcases` | 同上 | staging + 事务：`problem_case` + `judge_version + 1` + `operation_log`；单文件 `<= 1 MiB` |
| 18 | auth | PUT | `/api/admin/problems/{id}/testcases/{case_id}` | 同上 | 同上；可改排序/启用/文本内容 |
| 19 | auth | DELETE | `/api/admin/problems/{id}/testcases/{case_id}` | 同上 | 事务删除 + `judge_version + 1` + `operation_log`；提交后尽力清理无引用文件 |
| 20 | img | POST | `/api/admin/uploads/problem` | `problem:create` 或前缀 `problem:update` | UUID 落盘 `upload/problem/` + `operation_log`；审计失败删除孤儿文件 |
| 21 | zip | POST | `/api/admin/problems/{id}/testcases/upload` | 前缀 `problem:testcase:manage` + 本人或 `:all` | `mode=replace\|append`；ZIP 全量校验 → staging → 事务 + `judge_version + 1` + 审计 |
| 22 | zip | PUT | `/api/admin/problems/{id}/testcases/{case_id}/files` | 同上 | Multipart `input_file` / `output_file` 至少一项；原子替换 + 版本递增 + 审计 |

### 4.1 数据表归属

| 表 | 写入归属 | 读取方 |
| --- | --- | --- |
| `problem` | `problem`（创建/更新；`judge_version` 亦由 `testcase` 递增） | `problem` 公开/后台、后续 `rhenium-contest`、`rhenium-submission` |
| `problem_statistics` | `problem`（建题时初始化） | 公开列表/详情（`COALESCE(...,0)`） |
| `problem_case` | `testcase`（文本 CRUD、ZIP 批量、单点替换、删除） | `testcase` 列表/预览/下载/导出；判题机按磁盘读取 |
| `language` / `problem_language` | `language` 只读；`problem_language` 由 `problem` 重建 | `language` 目录、题面 `languages` |
| `tag` / `problem_tag` | `tag` CRUD；`problem` 更新时重建 `problem_tag` | `tag` 公开/后台、`problem` 列表与详情 |
| `issue_tag` | `tag` 删除时清理（跨域联表清理的唯一写点） | `rhenium-user` 工单 |
| `contest` / `contest_problem` | **只读**（防泄题锁查询） | `problem` 更新路径 |
| `operation_log` | `problem`、`tag`、`testcase`、`upload`（与业务写同事务） | 暂无读取端点 |

---

## 5. 验证基线与已知未覆盖项

### 5.1 归档验收基线（`65e90c7`）

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `cargo test --workspace --locked` | 本次复跑 **218 passed / 0 failed / 5 ignored**；归档验收记录记为 **224 passed / 5 ignored**（共 229） | 本次在 `git archive 65e90c7` 纯净副本上离线复跑（默认与 `--all-features` 均为 218），与归档记录相差 6 条，差异未复现，待复核（见下方说明） |
| `make fmt-check` | 通过 | 同一副本 `cargo fmt --all -- --check` 通过 |
| 契约一致性 | `./scripts/verify-contracts.sh` 6/6 零漂移 | 归档验收记录 |
| 前端 | `vp check` 通过、`vp test` 1/1 通过 | 归档验收记录 |
| OpenAPI 规模 | **57 paths / 72 operations / 130 schemas / 0 悬空 `$ref` / 0 个无类型 `Value` schema**；`/api/problem/ping` 已移除；`DELETE /api/admin/problems/{id}` 不存在 | 本次直接解析已提交 `contracts/openapi.json` 复核 |
| `cargo deny check all` / `cargo audit` | 402 依赖、0 漏洞、0 告警；advisory-db 快照 rev `35cac1c5054654c38bccc4e77818412dd03f1f3d`；保留 3 条既有 `serde 1.0.229` yanked 提示 | 归档验收记录（离线快照检查） |
| `make openspec-validate` | 20/20 主规格通过 | 快照含 20 个 `openspec/specs/*` 目录 |
| `make openspec-archived` | 6/6 归档变更通过 | 快照含 6 个 `openspec/changes/archive/*` 目录 |

> **测试条数说明（如实披露）**：归档记录为 224 passed / 5 ignored，本次在 `65e90c7` 纯净快照上以默认与 `--all-features` 两种方式复跑均为 **218 passed / 0 failed / 5 ignored**（`rhenium-problem` 侧为 `problem_core.rs` 14 条 + `shared.rs` 1 条）。差异 6 条无法在该快照复现，本文按实测值记录并保留归档数字，不做二者择一的断言。

### 5.2 已知未覆盖项（不得表述为已解决）

1. **5 条 `#[ignore]` 的真实 PostgreSQL 并发测试**：仍集中在 `rhenium-user` 的 `sysadmin_lock_tests.rs`，需要显式配置一次性 `DATABASE_URL`；本阶段未新增 live-DB 测试。
2. **离线环境未执行真实运行时联调**：本阶段为离线单测 + 真实临时目录文件 I/O + `oneshot` 路由测试；未启动 PostgreSQL / Redis / Docker 全栈，`problem`/`tag`/`testcase` 的 SQL 语义依赖归档验收环境。
3. **`StagedFileChanges` 的取消路径缺专门测试**：回滚依赖 `Drop` 实现，语义上覆盖了 `.await` 取消与 panic，但**没有做取消注入/panic 注入的专项单测**，目前由"事务失败路径"的测试间接覆盖。
4. **步骤四 Group B 未实现**：第三方判题机导入（`import-fps` / `import-hydro` / `import-qdu`）不在本阶段；SPJ/交互题的**实时沙箱编译**也延后到判题集成阶段，本阶段只做静态校验（`spj_language` 必须是 `is_spj = TRUE` 的启用语言）与持久化。
5. **既有判题基础设施安全债务未变**：`go-judge` 仍为 `privileged: true` 且开发栈仍发布 `5050:5050`；`rhenium-judger` 的 `/internal/compile-*` 仍是无应用鉴权的占位路由；`JudgeTaskMessage` 仍留在 OpenAPI `components.schemas`。

---

## 6. 后续竞赛域与判题域接入清单

**竞赛域（`rhenium-contest`）**

1. 权限沿用对称结构：`contest:update` 用于"自己的比赛"，`contest:update:all` 用于"所有比赛"，路由层前缀门 + 服务层 `require_owner_or_permission` 双守卫（与题目域完全同构）。
2. 赛内题目覆写（时间/内存/栈限制）必须走隔离键 `RedisKey::ContestProblemLimits`，**不得**写入全局题目缓存；下发判题时通过 `JudgeTaskMessage` 携带覆写值。
3. 与防泄题锁联动：比赛创建/更新时写 `contest_problem`，而题目侧 `visibility 2 → 1` 会查询 `contest.is_visible = TRUE AND end_time > NOW()`；新增"比赛开赛/延期"逻辑时必须保证 `end_time` 语义正确，否则锁会在错误的时间窗生效或失效。

**判题域（`rhenium-submission` / `rhenium-judger`）**

1. 取测试点的唯一合法方式：按 `(problem_id, judge_version)` 读取 `<data_dir>/judge/testcase/problem_<id>/`，不要从数据库读文件内容，也不要期待 Redis 里有字节。
2. 缓存键只放元信息：`RedisKey::ProblemJudgeInfo` 与 `RedisKey::ProblemTestcaseInfo` 携带版本号；版本变化即视为缓存未命中重新加载，不需要显式失效广播。
3. `judge_version` 由题目写路径单调递增，判题机侧应把它当作**不透明版本令牌**参与幂等判定（同一提交重复消费时比对版本，避免用新测试点重判旧提交）。