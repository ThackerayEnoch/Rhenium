# Rhenium 鉴权、RBAC、四级路由与配置/测试分层设计文档

- **状态日期**：2026-12-08
- **覆盖范围**：步骤二两个已归档 OpenSpec 变更——`2026-12-08-harden-auth-rbac-and-routes`（密码体系、单点会话、登录风控、扁平 RBAC、四级路由与 OpenAPI 安全契约）与 `2026-12-08-externalize-config-and-test-layout`（三层配置边界、分服务 TOML、Option A 测试分层）。
- **衔接前置设计文档**：[`docs/core-infrastructure-design.md`](core-infrastructure-design.md)、[`docs/common-base-design.md`](common-base-design.md)、[`docs/http-governance-and-seams-design.md`](http-governance-and-seams-design.md)。
- **对应基线提交**：
  - `214ea63` — `feat(auth,api,db): harden password hashing, session store, RBAC, four-tier routing, and OpenAPI security contracts`（30 个文件，+3854 / -87）。
  - `dfa6071` — `feat(config,auth,infra,api,judger): externalize per-service TOML config and adopt Option A test layout`（40 个文件，+3616 / -2373）。

> **事实口径**：本文所有模块签名、常量值、SQL 种子行与测试基线均以 `dfa6071` 提交快照为准，可用 `git show dfa6071:<path>` 直接复核。`dfa6071` 之后工作区存在步骤三（`implement-user-domain-core`）未提交改动，本文不引用任何未提交代码，也不含步骤三的规划内容。

---

## 1. 设计目标与 Deep Module 架构定位

### 1.1 阶段目标

在用户、题目、比赛、提交与后台运营等业务域开始铺量前，把"认证 / 鉴权 / 风控 / 配置"从"每个 handler 各自处理"抬升为"一次装配、处处复用"的安全底座：

1. **认证可插拔**：业务域只声明路由落在哪一档，不复制 Token 解析、会话续期与 401/403 语义。
2. **授权可声明**：权限以扁平字符串码表达，路由层声明式挂载；资源归属判断收口到单一守卫函数。
3. **配置可外置**：部署与业务可调项从代码常量迁到分服务 TOML，密钥仍只走环境变量，启动即校验失败。
4. **测试可分层**：黑盒进 `tests/`，白盒按 150 行阈值决定内嵌或拆分，生产文件回归可读。

### 1.2 三个 Deep Module

| Deep Module | 窄 Interface | 被隐藏的复杂度 | 业务域接入成本 |
| --- | --- | --- | --- |
| `rhenium-auth` | `hash_password` / `verify_password` / `validate_strong_password*`；`SessionStore::{issue_session, get_and_renew, logout, revoke_user_sessions}`；`LoginGuard::{check_ip_rate_limit, ensure_account_not_locked, record_login_failure, clear_login_failures}`；`CurrentUser` / `OptionalUser`；`PolicyGuard::require_*`；`require_auth_middleware` / `require_permission_middleware` | Argon2id 参数与 4 类历史哈希格式；Redis 单点会话的 4 段 Lua 原子脚本；滑动续期阈值；失败计数与 IP 限速窗口 | 一个挂载点 + 一个提取器 + `perm::` 常量 |
| `rhenium-infra::config` | `ApiConfig::load_from_env` / `JudgerConfig::load_from_env` | `env > TOML > default` 逐字段合并；`deny_unknown_fields` 与密钥键拒绝；结构体级边界校验 | 只读 `config.auth` 等字段 |
| `rhenium-api` | `build_router(app_state, &config.http)` | 四档装配、空档防护、中间件顺序、OpenAPI 安全契约、500 诊断透传 | 在本档 `Router` 上 `.nest(...)` |

依赖方向保持无环：`rhenium-core <- rhenium-infra <- rhenium-auth <- rhenium-api`，`rhenium-infra <- rhenium-judger`。配置数据结构和校验放在 `rhenium-infra::config`，由 `rhenium-auth` 重新导出（`AuthConfig`、`SessionConfig`、`LoginGuardConfig`、`PasswordPolicyConfig`），避免在两个 crate 内重复定义同一份配置语义。

---

## 2. 关键架构决策汇总表

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| 密码体系 | 新写入恒为 Argon2id PHC（`$argon2id$...`，19 456 KiB / t=2 / p=1 / v=19）；只读兼容 `{bcrypt}` 与裸 `$2a$/$2b$/$2y$`、HustOJ/UJNOJ `{md5}`、裸 32 位十六进制 MD5；历史格式验证成功即返回 `VerifiedNeedsRehash`；CPU 密集操作全部走 `spawn_blocking` | 迁移期必须能验证存量口令，但绝不允许继续写入弱哈希；登录成功即可静默升级，无需强制改密；MD5/SHA-1 比较使用 `subtle::ConstantTimeEq`，杜绝计时侧信道；阻塞线程池隔离避免拖垮 Tokio worker |
| 单点会话 | 32 字节 `OsRng` 生成 256-bit 不透明 Token（Base64URL 无填充）；Redis 服务端存储 + 4 段 Lua 原子脚本完成签发/续期/登出/按用户吊销；`SessionStore` 内置 `Backend::InMemory` Seam | 单用户单活跃会话，新登录即踢掉旧 Token；改角色、封禁、踢下线后权限立即失效（修复旧实现只读缓存的陈旧权限问题）；脚本原子性消除"删旧建新"之间的并发窗口；InMemory Seam 让全部 401/403/续期路径在离线 `oneshot` 测试中可验证 |
| 登录风控 | `LoginGuard` 双维度：账号维度失败锁定（`rhenium:auth:fail:{username}`）+ IP 维度固定窗口限速（`rhenium:auth:ip_speed:{ip}`）；失败计数解析失败按内部错误处理（Fail-Closed） | 撞库与爆破是两个独立维度，必须分别限流；计数读取解析失败时放行等于给攻击者留后门，因此选择拒绝（Fail-Closed）而非"当作 0"；账号归一化（trim + ASCII 小写）避免大小写绕过 |
| 扁平 API RBAC | 6 个系统角色常量 + 37 个扁平权限码 `module:action[:scope]`；`PolicyGuard` 精确/前缀匹配 + 显式 `sysadmin` 旁路；前缀匹配要求 `:` 边界；幂等 SQL 种子（`ON CONFLICT DO NOTHING`）+ 反漂移单测 | 业务域不需要维护权限树，新增端点只是新增一个常量；`:` 边界避免 `problem:view` 误匹配 `problem:viewer`；sysadmin 全量旁路避免每加一个权限就要补一次绑定；单测直接读种子 SQL 断言 6 角色/37 码/幂等子句，防止代码与种子漂移 |
| 四级路由与 OpenAPI 安全契约 | `public` / `optional_auth` / `authenticated` / `admin_monitor` 四档显式装配；Axum 0.8 `has_routes()` 空档防护；`bearer_auth` + `cookie_auth` 双安全方案；500 诊断透传 `user_id` | 档位即契约：路由落在哪档一眼可见，403 不会被降级成 404；`route_layer` 对空 `Router` 会 panic，泛型代码必须先 `has_routes()`；OpenAPI 必须与运行时保护一致，否则前端按"无鉴权"生成的调用会全部 401；500 记录带 `user_id` 才能在事故中定位到人，但不回传给客户端 |
| 三层配置边界 | 分服务 TOML（`config/api.example.toml` / `config/judger.example.toml`）+ `RHENIUM_CONFIG`；优先级 `环境变量 > TOML > 安全默认值`；`#[serde(default, deny_unknown_fields)]`；密钥键结构性排除；仅外置部署/业务可调项 | 只用真正常变的参数，避免把 Argon2 成本参数、内部 TTL 等工程常量暴露成运维面；密钥不进 VCS 中的 TOML；未知字段直接拒绝，防止"写了但不生效"的静默配置漂移；两服务 schema 严格隔离，judger 拒绝 `[database]`/`[http]`/`[auth]` |
| 测试分层 | 方案 A：黑盒行为/契约/集成测试进 `tests/`；白盒单测 `<= 150` 行可内嵌；超长白盒拆同级 `*_tests.rs`（`#[cfg(test)] #[path = "..."] mod <name>_tests;`） | 生产文件不再被 150~410 行测试淹没，diff 噪音显著下降；`#[path]` 子模块仍保留对私有项的访问；阈值给出可机检的统一标准，避免"是否该拆"的反复争论 |

---

## 3. 核心流程

### 3.1 认证与四级路由请求链路

```mermaid
flowchart LR
    Req["客户端请求<br/>Authorization: Bearer 或 Cookie: Authorization"] --> Gov["governance_middleware<br/>RequestContext + trace_id + 超时/413 统一信封"]
    Gov --> Tier{"路由分档"}
    Tier -->|"public"| Pub["业务 handler<br/>匿名可访问"]
    Tier -->|"optional_auth"| Opt["optional_auth_middleware<br/>无 Token 或失效 Token 继续匿名"]
    Tier -->|"authenticated"| Auth["require_auth_middleware<br/>缺 Token 得 401 AUTH_UNAUTHORIZED<br/>失效 Token 得 401 AUTH_TOKEN_EXPIRED"]
    Tier -->|"admin_monitor"| Auth
    Auth --> Store["SessionStore::get_and_renew<br/>Redis Lua 滑动续期 或 InMemory Seam"]
    Opt --> Store
    Store --> Inject["AuthSession 注入 request.extensions"]
    Inject --> Guard{"admin_monitor 档?"}
    Guard -->|"是"| Perm["PolicyGuard::require_permission(monitor:view)<br/>sysadmin 旁路 缺失得 403 PERM_FORBIDDEN"]
    Guard -->|"否"| Handle["业务 handler<br/>CurrentUser / OptionalUser"]
    Perm --> Handle
    Handle --> Resp["Response 扩展写入 AuthenticatedUserId"]
    Resp -.->|"仅 500"| Rec["record_internal_error<br/>SystemErrorRecord.context.user_id"]
```

装配顺序即执行顺序，由 `main.rs` 的 `assemble_four_tier_router` 固定：

- 认证层通过 `route_layer` 包在权限层之外，因此**未登录必然先得到 401，已登录但无权限才得到 403**，不会被权限层抢先判成 403。
- 只有 `admin_monitor` 档同时挂 `require_auth_middleware` 与 `require_permission_middleware(perm::MONITOR_VIEW)`；`authenticated` 档只挂认证。
- 每档在挂层前都判断 `Router::has_routes()`：Axum 0.8 的 `route_layer` 对没有任何路由的 `Router` 会直接 panic（`Adding a route_layer before any routes is a no-op`），官方文档明确建议泛型代码先用 `has_routes()` 判断。当前 `optional_auth` 档即为空（`RouteTiers.optional_auth = None`），空档防护保证后续业务域按需填充时不会把启动打崩。

### 3.2 单点会话签发与互踢

```mermaid
sequenceDiagram
    autonumber
    participant H as 登录 handler
    participant S as SessionStore
    participant R as Redis
    H->>S: issue_session(&AuthSession)
    S->>S: OsRng 填充 32 字节 转 Base64URL 无填充 Token
    S->>R: EVAL 单脚本 先 GET login_user:{uid}
    R-->>S: 旧 Token 或 nil
    S->>R: DEL login_token:{旧} 并 ZREM online_tokens {旧}
    S->>R: SET login_token:{新} session_json EX ttl
    S->>R: SET login_user:{uid} {新} EX ttl
    S->>R: ZADD online_tokens {expires_at_unix} {新}
    R-->>S: 1
    S-->>H: IssuedSession { token, expires_at_unix }
```

四段脚本各自保证的不变量：

| 脚本（代码内 `const` 名） | 触发点 | 关键原子操作 | 不变量 |
| --- | --- | --- | --- |
| `LUA_ISSUE` | `issue_session` | `GET login_user` → `DEL` 旧 Token 键 → `ZREM` 旧索引 → `SET` 新 Token/反向映射（`EX`）→ `ZADD` 索引分数为过期时间戳 | 同一用户任一时刻至多一个有效 Token，新登录即互踢 |
| `LUA_RENEW` | `get_and_renew` | `GET` Token 与 `TTL` → 仅当 `TTL <= renew_threshold_secs` 时 `EXPIRE` Token 键与反向映射键、并 `ZADD` 新分数 | 滑动续期只在"剩量低于阈值"时发生，不会把长会话无限延长成永久会话 |
| `LUA_LOGOUT_SESSION` | `logout` | `GET` → `DEL` Token → `ZREM` 索引 → 用 `pcall(cjson.decode)` 解出 `user_id`，仅当反向映射仍指向本 Token 时 `DEL` | 登出幂等；陈旧 Token 的登出不会误删同用户新会话的反向映射 |
| `LUA_REVOKE` | `revoke_user_sessions` | `GET login_user` → `DEL` Token 键 → `DEL` 反向映射 → `ZREM` 索引 | 封禁/踢下线/角色变更后，下一次请求立即 401 |

### 3.3 配置加载与优先级解析

```mermaid
flowchart TD
    Start["进程启动<br/>ApiConfig::load_from_env / JudgerConfig::load_from_env"] --> HasPath{"RHENIUM_CONFIG 是否设置"}
    HasPath -->|"未设置"| Def["安全代码默认值"]
    HasPath -->|"已设置"| Read["read_config_file<br/>UTF-8 路径校验 空路径拒绝 文件缺失即失败"]
    Read --> Parse["toml::from_str 反序列化分服务 FileConfig<br/>每节 serde default 与 deny_unknown_fields"]
    Parse -->|"语法错误 / 未知字段 / 密钥键"| Fail["Fail-Fast<br/>AppError::Internal 拒绝启动"]
    Parse --> Merge["逐字段合并 env > TOML > default"]
    Def --> Merge
    Merge --> Validate["validate()<br/>Session / LoginGuard / PasswordPolicy / Storage / Http / Mq / GoJudge"]
    Validate -->|"越界 非法 URL 非法来源"| Fail
    Validate --> Ok["ApiConfig / JudgerConfig"]
```

---

## 4. 分模块详细设计

### 4.1 密码体系（`rhenium-auth::password`）

- 文件：[`backend/crates/rhenium-auth/src/password.rs`](../backend/crates/rhenium-auth/src/password.rs)（211 行，测试已拆至 `password_tests.rs`）。
- 常量：`ARGON2_MEMORY_KIB = 19_456`、`ARGON2_TIME_COST = 2`、`ARGON2_PARALLELISM = 1`、`MIN_PASSWORD_LEN = 8`、`MAX_PASSWORD_LEN = 64`。
- 接口：
  - `async fn hash_password(password: String) -> AppResult<String>`
  - `async fn verify_password(password: String, stored: String) -> AppResult<VerifyOutcome>`
  - `fn verify_password_sync(&str, &str) -> VerifyOutcome`（纯函数，单测主力）
  - `fn validate_strong_password(&str) -> AppResult<()>` 与 `validate_strong_password_with_policy(&str, PasswordPolicyConfig)`
  - `enum VerifyOutcome { Verified, VerifiedNeedsRehash, Invalid }`
- 强度校验：长度落在 `[min_len, max_len]`（默认 8..=64），逐字符必须为 ASCII 可打印字符（`is_ascii_graphic`，因此空格与换行一律拒绝，避免旧实现 `cleanBlank` 静默改写口令），且至少各含一个字母与一个数字；失败返回 `ValidationFailed`。
- 验证决策表：

  | 存储格式 | 判定依据 | 返回 |
  | --- | --- | --- |
  | `$argon2...$`（无前缀） | 算法为 `argon2id`、`version == 19`、`m >= 19 456`、`t >= 2`、`p >= 1` | `Verified` |
  | `$argon2...$` 参数弱于基线，或算法为 `argon2i`/`argon2d` | 可验证但需升级 | `VerifiedNeedsRehash` |
  | `{argon2}$argon2...`（带前缀历史数据） | 强制重算 | `VerifiedNeedsRehash` |
  | `{bcrypt}$2...`、裸 `$2a$`/`$2b$`/`$2y$` | `bcrypt::verify` | `VerifiedNeedsRehash` / `Invalid` |
  | `{md5}` + Base64 | 解码后总长 `21..=64` 字节：前 20 字节为 `SHA1(MD5_hex(pw) ‖ salt)` 摘要、其余为 salt，`ConstantTimeEq` 比较 | `VerifiedNeedsRehash` / `Invalid` |
  | 32 位十六进制（大小写不敏感） | 裸 MD5 16 字节摘要，常量时间比较 | `VerifiedNeedsRehash` / `Invalid` |
  | 空串、无法解析、未知前缀 | — | `Invalid`（不 panic、不回显存储格式） |

- 安全不变量：写入路径只产出 `$argon2id$`；任何历史格式验证成功都只用于"放行本次登录"，调用方必须按 `VerifiedNeedsRehash` 触发重算；盐由 `SaltString::generate(&mut OsRng)` 生成，同一明文两次哈希结果不同；全程不记录明文或哈希。

### 4.2 单点会话（`rhenium-auth::session`）

- 文件：[`backend/crates/rhenium-auth/src/session.rs`](../backend/crates/rhenium-auth/src/session.rs)（469 行）。
- 结构：`SessionStore { backend: Backend, config: SessionConfig }`，`enum Backend { Redis(Box<CacheClient>), InMemory(Arc<Mutex<MemorySessions>>) }`；`IssuedSession { token, expires_at_unix }`。
- 构造：`new(cache)`、`with_config(cache, SessionConfig)`（先 `validate()`）、`in_memory()`、`in_memory_with_config(config)`，另有 `impl From<CacheClient>`；测试期提供 `in_memory_at(now)` 与 `set_test_now` 注入时钟。
- 方法语义：

  | 方法 | 语义 | 失败/边界 |
  | --- | --- | --- |
  | `issue_session(&AuthSession)` | 生成 Token、写入正/反向映射与在线索引，返回绝对过期 Unix 秒 | 存储异常返回 `Internal`；旧 Token 原子清除 |
  | `get_session(&str)` | 只读查询，不续期 | 空 Token 返回 `None`；JSON 损坏返回 `Internal` |
  | `get_and_renew(&str)` | 查询并按阈值滑动续期 | 空 Token / 已过期返回 `None` |
  | `logout(&str)` | 删除 Token 与索引，必要时清理反向映射 | 空 Token 视为成功（幂等） |
  | `revoke_user_sessions(UserId)` | 按用户吊销，返回是否确有会话被删 | 该用户无会话返回 `false` |
  | `update_session_keep_ttl(&str, &AuthSession)` | `SET ... XX KEEPTTL` 刷新载荷但保留剩余 TTL | 键不存在返回 `false` |
  | `count_online_sessions()` | 先 `ZREMRANGEBYSCORE -inf now` 清理过期索引再 `ZCARD` | 返回当前在线会话数 |

- Redis 键布局（来自 `rhenium-infra::cache::RedisKey::as_key`）：`rhenium:auth:token:{token}`、`rhenium:auth:user:{uid}`、`rhenium:auth:online_tokens`（ZSet，分数=过期时间戳）、`rhenium:auth:fail:{username}`、`rhenium:auth:ip_speed:{ip}`。
- 安全不变量：Token 为 256-bit 随机值且不含任何用户信息；会话内容（`user_id`、`username`、`roles`、`perms`）只存在于服务端存储，客户端仅持有不透明串；`sysadmin` 判定读取的是会话快照，因此角色变更必须配合 `revoke_user_sessions` 才能立即生效——这也是该 API 必须存在的原因。
- 测试 Seam：`Backend::InMemory` 与真实 Redis 分支共享同一套方法语义（互踢、续期、登出、吊销、计数），因此离线测试覆盖的是行为契约而非 Redis 命令本身。

### 4.3 登录风控（`rhenium-auth::login_guard`）

- 文件：[`backend/crates/rhenium-auth/src/login_guard.rs`](../backend/crates/rhenium-auth/src/login_guard.rs)（363 行，内嵌测试 109 行，未超 150 行阈值故保留内嵌）。
- 配置：`LoginGuardConfig { max_fail_attempts, fail_window_secs, ip_rate_limit, ip_window_secs }`，默认 `5 / 600 / 10 / 60`。
- 接口与语义：

  | 方法 | Redis 行为 | 判定 |
  | --- | --- | --- |
  | `check_ip_rate_limit(ip)` | `LUA_INCREMENT_FIRST_TTL`：`INCR`，仅首次计数时 `EXPIRE ip_window_secs` | 计数 `> ip_rate_limit` 返回 `RateLimitExceeded`（HTTP 429） |
  | `ensure_account_not_locked(username)` | `GET rhenium:auth:fail:{username}` 后 `parse::<u64>()` | 计数 `>= max_fail_attempts` 返回 `AuthAccountLocked`（HTTP 403） |
  | `record_login_failure(username)` | `LUA_INCREMENT_REFRESH_TTL`：`INCR` 后每次 `EXPIRE fail_window_secs` | 返回累计失败次数；TTL 随每次失败顺延 |
  | `clear_login_failures(username)` | `DEL` 失败计数键 | 登录成功后调用 |

- 归一化：`normalize_username` 做 `trim` + ASCII 小写，空值返回 `ValidationFailed`；`normalize_ip` 做 `trim`，空值返回 `Internal`（拿不到客户端 IP 属于服务端问题，不能静默跳过限流）。
- **Fail-Closed 契约**：失败计数解析失败（被写入非数字）以 `AppError::internal` 冒泡，绝不 `unwrap_or(0)`；即"读不懂计数"时宁可拒绝登录，也不放行。
- 错误码到 HTTP 的映射以 `rhenium-core::ErrorCode::default_http_status` 为准：`AUTH_ACCOUNT_LOCKED` 归入 `403 FORBIDDEN`，`RATE_LIMIT_EXCEEDED` 归入 `429 TOO_MANY_REQUESTS`；前端判断需按错误码而非状态码区分"锁定"与"限流"。

### 4.4 扁平 API RBAC（`rhenium-auth::rbac`）

- 文件：[`backend/crates/rhenium-auth/src/rbac.rs`](../backend/crates/rhenium-auth/src/rbac.rs)（158 行）。
- 6 个系统角色常量（`mod role`）：`SYSADMIN = "sysadmin"`、`ADMIN = "admin"`、`PROBLEM_EDITOR = "problem_editor"`、`TEACHER = "teacher"`、`COLLABORATOR = "collaborator"`、`USER = "user"`。
- 37 个扁平权限码（`mod perm`）按域分布：

  | 域 | 权限码 | 数量 |
  | --- | --- | --- |
  | `user` | `user:view:all`、`user:create`、`user:update`、`user:update:nickname`、`user:delete` | 5 |
  | `role` | `role:view`、`role:view:all`、`role:update`、`role:assign` | 4 |
  | `perm` | `perm:view`、`perm:manage` | 2 |
  | `online` | `online:view`、`online:delete` | 2 |
  | `login_log` | `login_log:view` | 1 |
  | `whitelist` | `whitelist:view`、`whitelist:manage` | 2 |
  | `notice` | `notice:view`、`notice:manage` | 2 |
  | `issue` | `issue:view:all`、`issue:manage` | 2 |
  | `system_config` | `system_config:view`、`system_config:update` | 2 |
  | `problem` | `problem:view`、`problem:view:all`、`problem:create`、`problem:update`、`problem:delete`、`problem:testcase:manage` | 6 |
  | `tag` | `tag:manage` | 1 |
  | `contest` | `contest:view`、`contest:view:all`、`contest:create`、`contest:update`、`contest:delete` | 5 |
  | `submission` | `submission:view:all` | 1 |
  | `judge` | `judge:rejudge` | 1 |
  | `monitor` | `monitor:view` | 1 |

- `PolicyGuard` 方法：

  | 方法 | 语义 | 失败 |
  | --- | --- | --- |
  | `is_sysadmin` / `has_role` | 角色判断，`sysadmin` 恒真 | — |
  | `has_permission` | 会话 `perms` 精确包含 | — |
  | `has_permission_prefix` | 等于前缀，或 `strip_prefix` 后余下部分以 `:` 开头 | — |
  | `require_role` / `require_permission` / `require_permission_prefix` | 断言式封装 | `PermForbidden`（403） |
  | `require_owner_or_permission(session, owner_id, override_permission)` | `session.user_id == owner_id` 或持有覆盖权限或 `sysadmin` | `PermResourceOwnershipRequired`（403） |

- 防御性细节：`has_role`/`has_permission`/`has_permission_prefix` 对空字符串一律返回 `false`，避免"空权限码"意外放行。
- 路由层中间件：`require_permission_middleware` / `require_permission_prefix_middleware` 从请求扩展取 `AuthSession`；缺失返回 `AuthUnauthorized`，不足返回 `PermForbidden`。权限通过 `State<&'static str>` 注入，因此挂载点写的是常量而非运行时字符串。
- 反漂移单测 `rbac_seed_contains_all_declared_roles_and_permissions` 直接 `include_str!` 读取 `db/seed/001_init_rbac_languages.sql`，断言 6 个角色码、37 个权限码以及 `ON CONFLICT (code) DO NOTHING` / `ON CONFLICT (role_id, permission_id) DO NOTHING` 均存在。

### 4.5 提取器与认证中间件（`rhenium-auth::middleware`）

- 文件：[`backend/crates/rhenium-auth/src/middleware.rs`](../backend/crates/rhenium-auth/src/middleware.rs)（129 行）。
- `CurrentUser(pub AuthSession)`：`FromRequestParts`，`Rejection = AppError`，缺失即 `AuthUnauthorized`。
- `OptionalUser(pub Option<AuthSession>)`：`Rejection = Infallible`，匿名时给 `None`。
- `require_auth_middleware`：提取 Token → `get_and_renew` → 注入 `AuthSession` → 调用下游 → 在响应扩展写入 `AuthenticatedUserId(user_id)`。
- `optional_auth_middleware`：无 Token 或存储读取失败都继续匿名（后者仅 `tracing::warn!`），有有效会话则与强制档一致地注入会话与 `AuthenticatedUserId`。
- `auth_middleware`：保留的兼容外壳，内部构造 `SessionStore::new(cache)` 后委托给 `require_auth_middleware`。
- Token 提取顺序：先 `Authorization: Bearer <token>`（去前缀并 trim，空串视为无 Token），再逐个 `Cookie` 头按 `;` 拆分，取名为 `Authorization` 的键值。Cookie 名比较是**大小写敏感**的，与其他 Cookie 并存时不依赖拆分顺序。
- Token 缺失与 Token 失效是两种不同语义：缺失 → `AUTH_UNAUTHORIZED`；提交了但查不到/已过期 → `AUTH_TOKEN_EXPIRED`。前端可据此区分"未登录"与"登录态过期"。
- `AuthenticatedUserId` 只在响应阶段插入，且仅认证中间件会写；它在 `http.rs` 的 `record_internal_error` 中被 `remove` 后写入错误日志上下文，绝不进入响应体。

### 4.6 分服务配置（`rhenium-infra::config`）

- 文件：[`backend/crates/rhenium-infra/src/config.rs`](../backend/crates/rhenium-infra/src/config.rs)（724 行）。
- 三个入口层次：`load_from_env()`（读取 `RHENIUM_CONFIG` + 进程环境）→ `from_path_and_lookup(path, lookup)`（读文件）→ `from_toml_and_lookup(Option<&str>, lookup)`（纯函数，测试主力）；`from_lookup` 等价于"无 TOML"。
- TOML 反序列化目标（全部 `#[serde(default, deny_unknown_fields)]`，逐字段 `Option<T>`，缺省回落代码默认值）：

  | 服务 | 节 | 键 |
  | --- | --- | --- |
  | API（`config/api.example.toml`） | `[server]` | `bind_addr`、`judger_internal_url` |
  | | `[http]` | `trust_proxy_headers`、`cors_allowed_origins`、`request_timeout_secs`、`max_body_bytes` |
  | | `[database]` | `max_connections`、`min_connections`、`acquire_timeout_secs`、`idle_timeout_secs`、`max_lifetime_secs` |
  | | `[mq]` | `consumer_prefetch` |
  | | `[storage]` | `data_dir`、`max_image_bytes` |
  | | `[auth.session]` | `token_ttl_secs`、`renew_threshold_secs` |
  | | `[auth.login_guard]` | `max_fail_attempts`、`fail_window_secs`、`ip_rate_limit`、`ip_window_secs` |
  | | `[auth.password]` | `min_len`、`max_len` |
  | Judger（`config/judger.example.toml`） | `[server]` | `bind_addr`、`max_concurrency` |
  | | `[mq]` | `consumer_prefetch` |
  | | `[storage]` | `data_dir` |
  | | `[go_judge]` | `url`、`http_timeout_secs` |

- 优先级实现：数值/布尔走 `env_or(lookup, "ENV_KEY", toml.unwrap_or(default))`，字符串走 `value(lookup, "ENV_KEY", toml_or_default)`；`DATA_DIR` 用 `lookup("DATA_DIR").or(file.storage.data_dir)`，`CORS_ALLOWED_ORIGINS` 由环境变量按逗号解析（显式空串即清空 TOML 中的来源列表）。
- 密钥结构性排除：`DATABASE_URL`、`REDIS_URL`、`AMQP_URL`、`GO_JUDGE_TOKEN` 只从环境变量读取，TOML schema 中不存在这些键；配合 `deny_unknown_fields`，把它们写进 TOML 会在启动时直接失败。
- 校验边界：

  | 结构 | 规则 |
  | --- | --- |
  | `SessionConfig` | `token_ttl_secs > 0`、`renew_threshold_secs > 0`、`renew_threshold_secs < token_ttl_secs`、两者 `<= i64::MAX` |
  | `LoginGuardConfig` | 4 个字段均 `> 0`，两个窗口 `<= i64::MAX` |
  | `PasswordPolicyConfig` | `min_len >= 8`、`max_len >= min_len`、`max_len <= 128` |
  | `StorageConfig` | `data_dir` 绝对路径、不含 NUL、不含 `..`；`max_image_bytes > 0` |
  | `HttpConfig` | 超时与 Body 上限 `> 0`；来源不得为 `*`、不得含空白、不得带路径/查询/片段 |
  | `GoJudgeConfig` | `http://` 或 `https://` 前缀，`http_timeout_secs > 0` |
  | `ApiConfig` | `bind_addr` 非空、`judger_internal_url` 为 HTTP(S)、`redis_url` 为 `redis://` 或 `rediss://` |
  | `JudgerConfig` | `max_concurrency > 0`、`bind_addr` 非空，且 `mq`/`storage`/`go_judge` 均通过校验 |

- Fail-Fast 行为：`RHENIUM_CONFIG` 路径非 UTF-8、空白路径、文件缺失、TOML 语法错误、未知字段、越界值，全部返回 `AppError::internal` 并拒绝启动；不存在"部分生效"的中间态。
- 黑盒反漂移测试 [`backend/crates/rhenium-infra/tests/config_loading.rs`](../backend/crates/rhenium-infra/tests/config_loading.rs) 通过 `include_str!` 解析仓库内真实模板，覆盖模板可解析、环境变量覆盖 TOML、空 CORS 清空、缺失/空白路径拒绝、API 与 Judger schema 隔离、密钥键与未知字段拒绝、以及安全边界越界拒绝。

### 4.7 API 入口装配（`rhenium-api`）

- 文件：[`backend/apps/rhenium-api/src/main.rs`](../backend/apps/rhenium-api/src/main.rs)（344 行）、[`openapi.rs`](../backend/apps/rhenium-api/src/openapi.rs)（113 行）、[`http.rs`](../backend/apps/rhenium-api/src/http.rs)（283 行）。
- 四档装配（`build_router` → `assemble_four_tier_router`）：

  | 档位（`RouteTiers` 字段） | 当前挂载 | 附加中间件 |
  | --- | --- | --- |
  | `public` | `/health`、`/api-docs/openapi.json`、`/api/user`、`/api/problem`、`/api/contest` | 无 |
  | `optional_auth` | 空（`None`，为后续"匿名但带个性化状态"的端点预留） | `optional_auth_middleware`（仅当非空） |
  | `authenticated` | `/api/submission` | `require_auth_middleware` |
  | `admin_monitor` | `/api/admin/monitor` | `require_auth_middleware`（外层）+ `require_permission_middleware(perm::MONITOR_VIEW)`（内层） |

- 装配顺序：各档先 `merge`，再 `with_state(AppState)`，最后由 `apply_http_governance` 叠加请求 ID、CORS、body 限制、超时与 500 诊断，保证治理层对所有档位一视同仁。
- `AppState` 通过 `FromRef` 暴露 9 个子状态：`CacheClient`、`SessionStore`、`PgPool`、`MqClient`、`LoginGuard`、`PasswordPolicyConfig`、`String`（`judger_internal_url`）、`StoragePaths`、`SystemErrorLogger`；业务 crate 只声明自己需要的子状态，主入口一次装配。
- OpenAPI 安全契约：`SecurityAddon`（`utoipa::Modify`）无条件写入两个方案——`bearer_auth`（HTTP bearer，`bearer_format = "opaque"`）与 `cookie_auth`（apiKey，`in = cookie`，`name = Authorization`）；`ping_submission` 与 `ping_monitor` 的 `#[utoipa::path]` 标注 `security(("bearer_auth" = []), ("cookie_auth" = []))`，public 端点不标注。单测同时断言"方案存在"与"受保护端点带 security、公开端点不带"，杜绝运行时保护与契约脱节。
- 500 诊断透传：`record_internal_error` 从响应扩展 `remove::<AuthenticatedUserId>()`，把 `user_id` 与 `method`、`uri`、`client_ip` 一起写入 `SystemErrorRecord.context`；客户端只收到脱敏的 `INTERNAL_ERROR` 信封与 `trace_id`。测试 `group_5_internal_errors_redact_messages_and_record_user_context` 验证：有会话的两条记录 `context["user_id"] == 42`，匿名两条为 `null`，且响应体不含内部细节。

### 4.8 RBAC 种子（`db/seed/001_init_rbac_languages.sql`）

- 文件：[`db/seed/001_init_rbac_languages.sql`](../db/seed/001_init_rbac_languages.sql)（170 行）。
- 幂等策略：`role` 以 `ON CONFLICT (id) DO NOTHING`，`permission` 以 `ON CONFLICT (code) DO NOTHING`，`role_permission` 以 `ON CONFLICT (role_id, permission_id) DO NOTHING`；`role` 与 `permission` 插入后各调用一次 `setval(pg_get_serial_sequence(...), MAX(id), TRUE)` 校正序列，重复执行不会产生重复行也不会耗尽序列。
- 角色绑定矩阵（由脚本中的 `JOIN ... ON (r.code = ...)` 逐条枚举而来）：

  | 角色 | 权限数 | 说明 |
  | --- | --- | --- |
  | `sysadmin` | 37 | 全量绑定（`r.code = 'sysadmin'` 无条件命中所有权限行） |
  | `admin` | 32 | 缺 `role:update`、`role:assign`、`perm:view`、`perm:manage`、`system_config:update` |
  | `problem_editor` | 9 | 题目、标签、测试点相关，加 `notice:view`、`issue:view:all` |
  | `teacher` | 18 | 题目/比赛/提交/判题与部分用户管理 |
  | `collaborator` | 9 | 题目更新、比赛更新、全量提交可见 |
  | `user` | 4 | `user:update:nickname`、`problem:view`、`contest:view`、`notice:view` |

- 说明：`sysadmin` 的全量绑定是"数据层友好"，但**运行时授权不依赖它**——`PolicyGuard` 对 `sysadmin` 直接旁路，因此新增权限码时即使忘记补绑定，超管也不会被锁死。

### 4.9 测试分层（Option A）

- 规范落点：[`docs/standards/rust.md`](standards/rust.md) 的"Test placement and configuration boundaries"。
- 规则：黑盒行为/契约/集成测试放 `tests/`；白盒单测 `<= 150` 行可内嵌 `#[cfg(test)] mod tests`；更长的白盒模块拆到同级 `*_tests.rs`，生产文件只保留 `#[cfg(test)] #[path = "<name>_tests.rs"] mod <name>_tests;`，私有项访问能力不变。
- 本次拆分的 9 个文件：`rhenium-api/src/http.rs`、`rhenium-auth/src/{middleware, rbac, session, password}.rs`、`rhenium-infra/src/{storage, config, db, cache/client}.rs`，对应新增 9 个 `*_tests.rs`。
- 现状核查（`dfa6071`）：仓库内仍有内嵌测试的文件中，最大块为 `rhenium-infra/src/error_log.rs` 的 130 行，其余均 `<= 150` 行，全部符合方案 A。
- 黑盒层新增 `backend/crates/rhenium-infra/tests/config_loading.rs`（7 个测试），直接解析仓库内真实 TOML 模板，防止"模板与 schema 漂移"。

---

## 5. 验证基线（`dfa6071`）

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `make fmt-check`（`cargo fmt --all -- --check`） | 通过 | 本次在 `dfa6071` 纯净快照上复核通过 |
| `make check`：`cargo test --workspace --locked` | **152 个测试全部通过，0 失败** | 本次在 `dfa6071` 纯净快照上离线复跑复核；其中包含 ts-rs `#[ts(export)]` 自动生成的 `export_bindings_*` 类型导出测试，Doc-tests 为 0 |
| `make check`：契约一致性 | 6/6 通过，零漂移 | `scripts/verify-contracts.sh` 的 6 项汇总比对（OpenAPI、ts 绑定、前端 `schema.d.ts` 各自导出到临时目录后逐项比对，全程只读） |
| `make check`：前端 | `pnpm run check` 与 `pnpm run test` 通过 | 归档验收记录 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 告警 | 归档验收记录 |
| `cargo deny check all` / `cargo audit` | 0 漏洞、0 告警、0 豁免 | 归档验收记录；`backend/deny.toml` 仅对上游版本不兼容的重复依赖做精确版本跳过 |
| `make openspec-validate` | 9/9 能力规格通过（`--all --strict`） | 快照含 9 个 `openspec/specs/*` 能力目录 |
| `make openspec-archived` | 3/3 归档变更通过 | 快照含 3 个 `openspec/changes/archive/*` 目录 |
| 全仓内嵌单测规模 | 0 个超 150 行（最大 130 行） | 本次按 `#[cfg(test)]` 块实测 |

> 未在本地复跑 `clippy` / `cargo deny` / `cargo audit` / 前端与契约脚本：这些门禁依赖完整工具链与前端 `node_modules`，本文据归档验收记录转录；Rust 测试与格式检查已在 `git archive dfa6071` 的纯净副本上实际复跑确认。

---

## 6. 已知未解决债务（诚实披露）

以下问题在 `dfa6071` 基线仍**未解决**，本文不将其表述为已修复：

1. **go-judge 沙箱特权与端口暴露**：`deploy/compose.infra.yml`、`deploy/compose.dev.yml`、`deploy/compose.prod.yml` 中的 go-judge 仍为 `privileged: true`；`compose.infra.yml` 与 `compose.dev.yml` 仍以 `${DEV_BIND_HOST:-127.0.0.1}:5050:5050` 发布端口。这是开发便利配置，**不构成安全隔离证据**；在完成内核边界、命名空间/能力、seccomp 与 LSM、设备与文件系统暴露、网络出口、资源限制、服务间认证与镜像固定等安全评审前，不得视为可承载不可信提交。
2. **`rhenium-judger` 内部编译端点未鉴权**：`/internal/compile-spj` 与 `/internal/compile-interactive` 仍是占位实现（分别返回 `"spj compile endpoint reserved"` / `"interactive compile endpoint reserved"`），既未调用 go-judge，也没有任何应用层鉴权；不得把它们当作可用的判题接口。
3. **无真实运行时联调**：本阶段验证均为离线单测与 `oneshot` 集成测试，未执行真实 Docker / PostgreSQL / Redis 运行时联调；会话 Lua 脚本的语义由 InMemory Seam 与单元测试覆盖，真实 Redis 上的 `EVAL` 行为尚未在 CI 中验证。
4. **`JudgeTaskMessage` 仍在 OpenAPI schema 中**：`openapi.rs` 的 `components(schemas(...))` 仍包含 `JudgeTaskMessage`。它是内部队列契约，逻辑上不应出现在 HTTP OpenAPI 中，属于既有技术债，需在后续契约收敛中移除。
5. **业务端点尚未接入**：本阶段明确不实现 `/api/auth/login`、注册与业务 CRUD；`AppState` 已持有 `LoginGuard` 与 `PasswordPolicyConfig`，但登录流程、`LoginGuard` 调用点与 `VerifiedNeedsRehash` 的静默升级落库仍待步骤三接入，当前不存在端到端的登录/迁移路径。

---

## 7. 后续业务域接入清单

新增一个受保护端点时的最小步骤（用于验证本阶段"零样板"目标）：

1. 在对应 crate 的路由函数中注册 handler（public / protected / admin 由 crate 自身导出）；
2. 在 `main.rs` 的对应档位 `Router` 上 `.nest(...)`；
3. handler 参数声明 `CurrentUser` 或 `OptionalUser`；
4. 若需权限，使用 `perm::` 常量并挂到 `admin_monitor` 档或新增一档 `require_permission_middleware`；
5. 在 `#[utoipa::path]` 上补 `security(("bearer_auth" = []), ("cookie_auth" = []))`，运行 `make sync-contracts` 与 `./scripts/verify-contracts.sh` 确认无漂移。