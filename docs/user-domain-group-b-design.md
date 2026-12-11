# Rhenium 用户域 Group B（公告、工单、动态系统配置与媒体上传）设计文档

- **状态日期**：2026-12-10
- **覆盖范围**：步骤三 Group B —— 归档 OpenSpec 变更 `2026-12-10-implement-user-domain-group-b`（站点公告、用户反馈工单与评论、动态系统配置管理、头像/站点/工单图片上传与独立 Body Limit 隔离）。
- **衔接前置设计文档**：[`docs/user-domain-design.md`](user-domain-design.md)（Group A：27 操作）、[`docs/auth-rbac-and-config-design.md`](auth-rbac-and-config-design.md)、[`docs/http-governance-and-seams-design.md`](http-governance-and-seams-design.md)。
- **对应基线提交**：`1ad723b` — `feat(user,api,infra): implement site notices, issues, system config, and media uploads`（43 个文件，+7393 / -696）。
- **规模合计**：Group A 27 操作 + Group B 20 操作 = 用户域 **47 操作**；整站 OpenAPI **51 操作 / 101 schemas**。

> **事实口径**：本文所有模块签名、DTO 字段、SQL 事务行为、路由档位与验证数字均以 `1ad723b` 提交快照为准，可用 `git show 1ad723b:<path>` 复核。文中不含 `rhenium-problem` 等其他业务域的后续未提交内容。

---

## 1. 架构增量定位

### 1.1 Group A → Group B 的增量

Group B **不新建 crate、不新增数据库迁移、不改 RBAC 种子**（仍是 6 角色 / 34 权限），只在既有 `rhenium-user` 内新增 4 个垂直切片，并在 `rhenium-api` 引入第五个装配档位与独立 Body Limit。

| 维度 | Group A（`20d1c6a`） | Group B（`1ad723b`） |
| --- | --- | --- |
| 用户域操作数 | 27 | **47**（+20） |
| OpenAPI 操作 / schema | 31 / 72 | **51 / 101** |
| 路由档位 | 4（`public`/`optional_auth`/`authenticated`/`admin_monitor`），`optional_auth` 为空 | **5**（新增 `authenticated_uploads`），`optional_auth` 首次生产装配 |
| 新增错误码 | — | `ConfigNotFound`（404）、`NoticeAlreadyExists`（409） |
| 新增存储类别 | — | `UploadCategory::Avatar`（`upload/avatar`） |
| 新增外部依赖 | — | 无（`tokio`/`uuid` 复用工作区既有依赖） |

### 1.2 四个新垂直切片

```
backend/crates/rhenium-user/src/
├── notice/  # mod.rs（公开读 + 管理路由）、service.rs（SQL/缓存/唯一冲突映射/审计）、dto.rs
├── issue/   # mod.rs、service.rs（三档可见性、状态/优先级守卫、评论、issue_tag）、dto.rs
├── config/  # mod.rs、service.rs（公开读 + 强 Schema 校验）、dto.rs
└── upload/  # mod.rs（Multipart 提取、响应头）、service.rs（校验/落盘/读盘/头像替换）、dto.rs
```

与 Group A 相同的约束：`mod.rs` 只做提取器、权限门与服务调用；事务、SQL、缓存与审计全部落在 `service.rs`；没有巨石 `dto.rs`，也没有对 HTTP DTO 加 `#[ts(export)]`。

### 1.3 路由工厂与子状态边界（`rhenium-user/src/lib.rs`）

| 工厂 | 需要的 `FromRef` 子状态 | 挂载点 |
| --- | --- | --- |
| `notice_public_routes<S>()` | `PgPool`、`CacheClient` | `/api`（`/notices`、`/notices/{id}`） |
| `issue_optional_routes<S>()` | `PgPool` | `/api`（`/issues`、`/issues/{id}`），位于 `optional_auth` 档 |
| `issue_authenticated_routes<S>()` | `PgPool` | `/api`（`POST /issues`、`PUT /issues/{id}`、`POST /issues/{id}/comments`） |
| `system_public_routes<S>()` | `PgPool`、`CacheClient` | `/api`（`/system/config`） |
| `upload_public_routes<S>()` | `StoragePaths` | `/api`（`/uploads/{category}/{filename}`） |
| `upload_authenticated_routes<S>()` | `PgPool`、`CacheClient`、`StoragePaths` | `/api`，位于 `authenticated_uploads` 档 |
| `admin_routes<S>()` | `PgPool`、`CacheClient`、`SessionStore`、`PasswordPolicyConfig` | `/api/admin`，额外合并 `notice::admin_routes`、`issue::admin_routes`、`config::admin_routes` |

值得注意的是 `upload_public_routes` **只需要 `StoragePaths`**——静态图片读取不触碰数据库与缓存，这是刻意的窄接口；而 `upload_authenticated_routes` 需要三个子状态，因为它要落盘并更新 `user_account`。

### 1.4 复用 Group A 的既有 Seam

- `shared::gated_permission(router, perm)`：把权限门挂在路由组级别，Group B 的全部管理端点复用该助手。
- `shared::record_admin_operation(tx, actor, op_type, target_type, target_id, AdminOperationContext)`：Group B 新增的统一审计入口，内部转调 `audit::record_operation_log`，保证审计行与业务写在同一事务。
- `shared::escape_like_pattern` / `validation_error` / `gated_permission`：公告关键字搜索与工单标题搜索都走同一转义实现，避免各自拼接 `ILIKE`。

---

## 2. 核心架构决策汇总表

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| `optional_auth` 档首次生产装配 | `/api/issues` 列表与详情挂入 `optional_auth` 档；`OptionalUser` 提取器把匿名、有效会话、失效会话统一收敛为 `Option<AuthSession>` | 工单需要"匿名看公开、登录看自己、管理员看全部"的连续可见性，若拆成 public + authenticated 两套路由会产生同一路径两条实现；无效/过期令牌按匿名降级（不报 401）与 `optional_auth_middleware` 既有语义一致。**例外**：查询参数 `?mine=true` 在没有会话时明确返回 401，因为"我的工单"在语义上必须有主体 |
| 上传独立 Body Limit | 新增第五档 `authenticated_uploads`，`with_body_limit(router, storage.max_image_bytes + 256 KiB)`；其余四档仍为 `http.max_body_bytes` | `http.max_body_bytes`（默认 2 MiB）保护 JSON 端点，而 `storage.max_image_bytes` 默认 10 MiB，若全局套 2 MiB 会在 `Multipart` 之前就把合法上传打成 413。把限额下沉到"按档位施加"而非"全局一个值"，既不放松 JSON DoS 防护，也不牺牲图片上传能力；256 KiB 是给 multipart 边界与字段头的有限余量 |
| 三层工单可见性 | 单一 SQL 谓词 `(i.is_visible OR i.user_id = $1 OR $2)`，`$1 = 会话用户`、`$2 = 是否持有 issue:view:all`；私有工单对越权者返回 404 而非 403 | 读路径用一个谓词同时表达三档，避免"先查再判"造成的二次查询与竞态；用 404 隐藏"该工单存在但你看不到"，防止枚举探测；写路径才用 403 明确表达"存在但无权" |
| 动态配置强 Schema + NUL 防护 | 已知键 `site.basic` / `auth.policy` / `home.banners` 各有 `#[serde(deny_unknown_fields)]` 结构体；其余任何键必须是 JSON 对象；写入前对整棵值递归扫描 NUL（含键名） | `system_config` 是运维可写的自由 JSON，若不加约束会变成存储型注入与 XSS 的温床；递归 NUL 检查覆盖嵌套数组/对象，避免下游把它拼进路径、日志或 SQL 文本时出问题；未知键只允许对象形态，为后续 Group C 留扩展空间 |
| 本地上传 + 读盘前校验 | UUID 文件名落盘（`{uuid}.{ext}`）、`create_new(true)` 防覆盖、写失败即删半成品；读路径先按扩展名判定格式、再解析 category、再用 `resolve_existing_file_within` 约束到目录内、读盘后二次魔数校验，响应固定 `X-Content-Type-Options: nosniff` | 上传目录是攻击面最大的地方：UUID 命名消除用户可控文件名，`create_new` 消除符号链接/竞态覆盖；"先扩展名、后路径、再魔数"三道关让路径穿越与非图片内容都在落盘/回读阶段被拦截；`nosniff` 阻止浏览器把伪装图片当 HTML 执行 |

---

## 3. 核心流程

### 3.1 五档路由与 Body Limit 隔离拓扑

```mermaid
flowchart TD
    API["rhenium-api build_router"] --> GOV["apply_http_governance_without_body_limit<br/>request_id + CORS + TraceLayer + 超时/500 诊断"]
    GOV --> L5{"按档位施加 Body Limit"}

    L5 -->|"http.max_body_bytes（默认 2 MiB）"| PUB["public 档"]
    L5 -->|"http.max_body_bytes"| OPT["optional_auth 档"]
    L5 -->|"http.max_body_bytes"| AUTH["authenticated 档"]
    L5 -->|"storage.max_image_bytes + 256 KiB（默认 10 MiB 余量）"| UP["authenticated_uploads 档<br/>require_auth_middleware"]
    L5 -->|"http.max_body_bytes"| MON["admin_monitor 档"]

    PUB --> P1["/api/notices、/api/notices/{id}"]
    PUB --> P2["/api/system/config"]
    PUB --> P3["/api/uploads/{category}/{filename}"]
    PUB --> P4["/api/auth/*、/api/users/rank、/api/users/{id}、problem/contest ping、/health"]

    OPT --> O1["GET /api/issues（OptionalUser）"]
    OPT --> O2["GET /api/issues/{id}（OptionalUser）"]

    AUTH --> A1["/api/users/me*、/api/admin/*、/api/submission/*"]
    AUTH --> A2["POST /api/issues、PUT /api/issues/{id}、POST /api/issues/{id}/comments"]

    UP --> U1["POST /api/users/me/avatar"]
    UP --> U2["POST /api/uploads/issue"]
    UP --> U3["POST /api/admin/uploads/site<br/>路由级 require_site_upload_permission"]

    MON --> M1["/api/admin/monitor/* → monitor:view"]
```

实现要点（`http.rs` + `main.rs`）：

- `apply_http_governance_without_body_limit` 保留 request_id、CORS、`TraceLayer`、超时与 500 诊断，但**不**挂 body limit；`apply_http_governance` 仍委托给它并在外层加标准限额，保持既有 `http_tests` 语义不变。
- 每个档位进入 `assemble_four_tier_router` 时统一套 `with_body_limit(router, limit)`（`DefaultBodyLimit::max` + `RequestBodyLimitLayer::new`），因此限额是**按档位**而非全局的。
- 超限仍返回 HTTP 413：治理层的 `normalize_payload_too_large` 只把响应体改写为统一 JSON 信封，不改状态码；chunked 请求体在 `Multipart` 解析前就被限额拦截，不会先吞内存再报错。

### 3.2 媒体上传与头像替换安全闭环

```mermaid
flowchart TD
    Req["POST 上传请求（multipart/form-data）"] --> Tier{"档位"}
    Tier -->|"authenticated_uploads"| Auth["require_auth_middleware<br/>无效会话 → 401"]
    Auth --> Perm{"站点图上传?"}
    Perm -->|"是"| Gate["require_site_upload_permission<br/>system_config:update 或 notice:manage"]
    Perm -->|"否"| Extract["ImageUpload 提取器<br/>读取 multipart 的 file 字段"]
    Gate --> Extract
    Extract --> Limit{"超过上传限额?"}
    Limit -->|"是"| E413["413（治理层统一信封）"]
    Limit -->|"否"| Valid["StoragePaths::validate_image_upload<br/>扩展名 + 魔数 + 大小"]
    Valid -->|"失败"| E400["400 ValidationFailed"]
    Valid --> Uuid["生成 UUID 文件名（uuid + 图片扩展名）<br/>create_new(true) 打开"]
    Uuid --> Write["write_all + flush"]
    Write -->|"写失败"| Cleanup1["删除半成品文件 → 500"]
    Write -->|"成功"| Flow{"哪种上传"}
    Flow -->|"issue / site"| Dto["返回 url / filename / content_type / size_bytes"]
    Flow -->|"avatar"| Tx["事务：SELECT avatar_url FOR UPDATE<br/>UPDATE user_account SET avatar_url"]
    Tx -->|"事务失败"| Cleanup2["删除新文件 → 500"]
    Tx -->|"成功"| Inv["invalidate UserProfile(user_id)"]
    Inv --> Prior{"旧头像是本地文件?"}
    Prior -->|"是"| Old["尽力删除旧 avatar 文件<br/>失败不影响响应"]
    Prior -->|"否"| Done["200 + 新 URL"]
    Old --> Done
    Dto --> Serve
    Done --> Serve["GET /api/uploads/{category}/{filename}<br/>扩展名 → category → 目录约束 → 魔数二次校验<br/>Content-Type + nosniff + Cache-Control"]
```

安全不变量：

- **写路径**：`create_new(true)` 保证不会覆盖同名文件；写失败时删除半成品，避免留下 0 字节孤儿文件。
- **数据库与文件的一致性**：头像上传是"先落盘、后事务"，事务失败就删除刚写入的文件；`operation_log` 失败时（站点图）同样回滚已落盘文件——文件系统不在事务里，因此用"补偿删除"而不是假装原子。
- **旧文件清理是尽力而为**：`extract_local_avatar_filename` 只接受 `/api/uploads/avatar/` 前缀 + 安全文件名 + 已知图片扩展名，外部 URL、可疑路径一律忽略；删除失败只记日志级别的 `let _ =`，不影响用户已成功的头像更新。
- **读路径**：`read_upload` 先按扩展名判定 `ImageFormat`（未知扩展名直接 400 `FilePathInvalid`，**在读盘之前**），再解析 category，再 `validate_safe_filename` + `resolve_existing_file_within`，目录必须是真实目录（符号链接目录 400，缺失 404），读盘后用魔数二次确认内容与扩展名一致。

---

## 4. 20 条接口全景矩阵

Group B 共 **20 个操作 / 16 条路径**（同一路径上的 GET+PUT、PUT+DELETE、GET+POST 各计为两个操作）。"档位"中 `auth` = `authenticated`，`auth_upload` = `authenticated_uploads`。

| # | 档位 | 方法 | 路径 | 权限 / 可见性守卫 | 事务、缓存与审计 |
| --- | --- | --- | --- | --- | --- |
| 1 | public | GET | `/api/notices` | 无（仅 `is_visible = TRUE`） | 排序 `is_pinned DESC, pin_priority DESC, created_at DESC, id DESC`；仅默认页（`page=1&page_size=20`）读写 `RedisKey::NoticeList` |
| 2 | public | GET | `/api/notices/{id}` | 无；隐藏或不存在 → 404 `NoticeNotFound` | `RedisKey::NoticeInfo(id)` 缓存 |
| 3 | auth | GET | `/api/admin/notices` | `notice:view` | 只读；可选 `keyword`（转义 `ILIKE`），含不可见公告 |
| 4 | auth | POST | `/api/admin/notices` | `notice:manage` | 事务：插入公告 + `operation_log`；`uk_notice_title` 冲突 → 409 `NoticeAlreadyExists`；提交后失效 `NoticeList` |
| 5 | auth | PUT | `/api/admin/notices/{id}` | `notice:manage` | 事务：更新 + `operation_log`；404 / 409 同 #4；失效 `NoticeInfo(id)` + `NoticeList` |
| 6 | auth | DELETE | `/api/admin/notices/{id}` | `notice:manage` | 事务：删除 + `operation_log`；404；失效 `NoticeInfo(id)` + `NoticeList` |
| 7 | **optional_auth** | GET | `/api/issues` | `OptionalUser`；匿名=仅公开，登录=公开+自己的，`issue:view:all`=全部；`?mine=true` 无会话 → 401 | 只读分页；支持 `status`/`priority`/`tag_id`/`keyword`/`mine`；`tag_id` 用 `EXISTS` 过滤 |
| 8 | **optional_auth** | GET | `/api/issues/{id}` | 同上；不可见或不存在 → 404 `IssueNotFound` | 返回标签 + 时间序评论 |
| 9 | auth | POST | `/api/issues` | `CurrentUser` | 事务：`issue` + `issue_tag` 原子写入；标题 `<=64`、描述 `<=10000`、优先级 `0..=2`、标签去重后 `<=10` 且必须存在 |
| 10 | auth | PUT | `/api/issues/{id}` | `CurrentUser` + 作者本人或 `issue:manage` | 作者仅可改自己未关闭（`status != 4`）的工单；管理员可改 `status 0..=4`/`priority 0..=2`/可见性/内容/标签 + `operation_log`；越权 → 403 `PermResourceOwnershipRequired` |
| 11 | auth | DELETE | `/api/admin/issues/{id}` | `issue:manage` | 事务：删 `issue_comment` + `issue_tag` + `issue` + `operation_log`；404 |
| 12 | auth | POST | `/api/issues/{id}/comments` | `CurrentUser`；需可见性校验 | 非管理员不能评论已关闭工单 → 400；评论 `<=10000`、禁 NUL |
| 13 | auth | DELETE | `/api/admin/issues/{id}/comments/{comment_id}` | `issue:manage` | 事务：删匹配评论 + `operation_log`；404 |
| 14 | public | GET | `/api/system/config` | 无（仅 `is_public = TRUE`） | 返回 `BTreeMap<String, Value>`；`RedisKey::SystemConfigPublic` 缓存 |
| 15 | auth | GET | `/api/admin/system-configs` | `system_config:view` | 只读；返回全部行（含 `is_public`、`updated_by`、`updated_at`） |
| 16 | auth | PUT | `/api/admin/system-configs/{key}` | `system_config:update` | 事务：`SELECT ... FOR UPDATE` 确认键存在（否则 404 `ConfigNotFound`）→ 强 Schema 校验 → 更新 + `operation_log`；提交后失效 `SystemConfigPublic` |
| 17 | auth_upload | POST | `/api/users/me/avatar` | `CurrentUser` | Multipart `file`；UUID 落盘 `upload/avatar/`；事务更新 `avatar_url`；失效 `UserProfile(me)`；尽力删旧本地头像 |
| 18 | auth_upload | POST | `/api/uploads/issue` | `CurrentUser` | UUID 落盘 `upload/issue/`；返回 `{url, filename, content_type, size_bytes}` |
| 19 | auth_upload | POST | `/api/admin/uploads/site` | `system_config:update` 或 `notice:manage` | UUID 落盘 `upload/site/`；事务写 `operation_log`，审计失败则删除已落盘文件 |
| 20 | public | GET | `/api/uploads/{category}/{filename}` | 无 | `UploadCategory::parse` + `resolve_existing_file_within` + 魔数二次校验；`Content-Type`、`nosniff`、`Cache-Control: public, max-age=86400` |

### 4.1 数据表归属

| 表 | 写入归属（本次实现） | 读取方 |
| --- | --- | --- |
| `notice` | `notice`（管理 CRUD） | `notice` 公开列表/详情（含缓存） |
| `issue` | `issue`（创建、作者/管理员更新、管理员删除） | `issue` 列表/详情（三档可见性） |
| `issue_comment` | `issue`（评论、管理员删除） | `issue` 详情（时间序） |
| `issue_tag` | `issue`（创建/更新时重建绑定、删除时级联清理） | `issue` 列表/详情 |
| `system_config` | `config`（管理员更新既有键） | `config` 公开读（`is_public`）与管理员列表 |
| `user_account.avatar_url` | `upload`（头像替换） | `profile`、`admin`、`issue` 作者摘要 |
| `operation_log` | `notice`、`issue`、`config`、`upload`（与业务写同事务） | 暂无读取端点 |

### 4.2 `system_config` 强 Schema 规则

| 键 | 结构约束 |
| --- | --- |
| `site.basic` | 对象：`site_name` 非空且 `<=64`；`subtitle <=128`；`footer <=256`；`deny_unknown_fields` |
| `auth.policy` | 对象：`allow_register: bool`、`require_student_no: bool`；`deny_unknown_fields` |
| `home.banners` | 对象 `{ items: [...] }`，`items.len() <= 20`；每项 `image_url` 非空 `<=255`、不得含控制字符/空白/反斜杠、且必须以 `/api/uploads/site/` 或 `http(s)://` 开头；`link_url` 必须为 `http(s)://` 或以单个 `/` 开头（拒绝 `//` 协议相对）；`deny_unknown_fields` |
| 其他既有键 | 必须是 JSON 对象（拒绝 `null` 与原始类型） |
| 所有键 | 写入前对整棵值（含嵌套对象键名）递归扫描 NUL，命中即 400 `ValidationFailed` |

---

## 5. 验证基线与已知未覆盖项

### 5.1 归档验收基线（`1ad723b`）

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `cargo test --workspace --locked` | 本次复跑 **202 passed / 0 failed / 5 ignored**；归档验收记录记为 **209 passed / 5 ignored** | 本次在 `git archive 1ad723b` 纯净副本上离线复跑（默认与 `--all-features` 均为 202），与归档记录相差 7 条，差异未能复现，需复核（见下方说明） |
| `make fmt-check` | 通过 | 同一副本 `cargo fmt --all -- --check` 通过 |
| 前端检查与单测 | `vp check` 通过、`vp test` 1/1 通过 | 归档验收记录 |
| 契约一致性 | `./scripts/verify-contracts.sh` 6/6 零漂移 | 归档验收记录 |
| OpenAPI 规模 | **51 operations / 101 schemas / 0 悬空 `$ref` / 0 个 `"Value"` 无类型 schema** | 本次直接解析已提交的 `contracts/openapi.json` 复核 |
| `cargo deny check all` / `cargo audit` | 0 漏洞、0 告警、0 豁免；advisory-db 快照 rev `35cac1c5054654c38bccc4e77818412dd03f1f3d` | 归档验收记录（离线快照检查） |
| `make openspec-validate` | 17/17 能力规格通过 | 快照含 17 个 `openspec/specs/*` 目录 |
| `make openspec-archived` | 5/5 归档变更通过 | 快照含 5 个 `openspec/changes/archive/*` 目录 |

> **测试条数说明（如实披露）**：归档记录为 209 passed / 5 ignored，本次在 `1ad723b` 纯净快照上以 `cargo test --workspace --locked` 与 `--all-features` 两种方式复跑，两次均为 **202 passed / 0 failed / 5 ignored**（各测试二进制合计：lib 单元测试 + 4 个 `rhenium-user` 黑盒测试文件 + `config_loading`），差异 7 条无法在该快照上复现。本文按**实测值**记录并保留归档数字，不做二者择一的断言。

### 5.2 已知未覆盖项（不得表述为已解决）

1. **5 条 `#[ignore]` 的真实 PostgreSQL 并发测试**：仍集中在 [`backend/crates/rhenium-user/src/sysadmin_lock_tests.rs`](../backend/crates/rhenium-user/src/sysadmin_lock_tests.rs)，忽略原因统一为需要显式配置的一次性 `DATABASE_URL`；Group B 未新增 live-DB 测试。
2. **离线环境未执行真实运行时联调**：本阶段验证为离线单测 + `oneshot` 路由测试；Group B 的图片上传黑盒测试使用**真实临时目录**（`StoragePaths` + 真实文件读写），但未启动 PostgreSQL / Redis / Docker 全栈，`notice`/`issue`/`config` 的 SQL 语义仍依赖归档验收环境。
3. **既有基础设施安全债务未变**：`go-judge` 仍为 `privileged: true` 且开发栈仍发布 `5050:5050`；`rhenium-judger` 的 `/internal/compile-*` 仍是无应用鉴权的占位路由；`JudgeTaskMessage` 仍留在 OpenAPI `components.schemas` 中。
4. **上传目录依赖本地磁盘与运维备份**：图片只落本机 `data_dir/upload/*`，无对象存储、无跨节点共享、无清理任务；多副本部署时头像/站点图不会自动同步，属于当前架构的已知边界而非缺陷修复项。
5. **标签目录 CRUD 不在本阶段**：`issue_tag` 只做既有 `tag` 的绑定与解绑，`tag` 的增删改归属未来的 `rhenium-problem`。

---

## 6. 后续接入清单

1. **新增 Group C 端点**：沿用既有模式在 `rhenium-user` 内开新垂直目录（`mod.rs` / `service.rs` / `dto.rs`），管理端点用 `shared::gated_permission`，写操作统一 `record_admin_operation` 与业务写同事务。
2. **需要匿名可见的业务读取**：挂 `optional_auth` 档并用 `OptionalUser`，不要复制两份路由；若某查询参数隐含登录语义（如 `mine=true`），在 handler 内显式返回 401。
3. **新增上传类别**：在 `rhenium-infra::storage::UploadCategory` 增加变体（`parse` / `as_dir_name` / `upload_dir` / `ensure_base_dirs` 四处同步），上传路由挂 `authenticated_uploads` 档以继承独立 Body Limit。
4. **新增可写 `system_config` 键**：必须在 `config/service.rs::validate_system_config_value` 增加强类型分支，否则会落到"任意 JSON 对象"的宽松分支。
5. **新增契约**：补 `#[utoipa::path]`（public 不写 `security`；`optional_auth` 写 `security(...)` 且带空对象 `()` 表示可选认证；受保护写 `bearer_auth` + `cookie_auth`），在 `openapi.rs` 注册后跑 `make sync-contracts` + `./scripts/verify-contracts.sh`。