# Rhenium 用户域（Group A 身份、账号、RBAC、安全审计与排行榜）设计文档

- **状态日期**：2026-12-09
- **覆盖范围**：步骤三 Group A —— 归档 OpenSpec 变更 `2026-12-09-implement-user-domain-core`（`rhenium-user` 认证生命周期、公开资料与全局排行、后台用户管理、RBAC 管理、在线会话与登录审计、IP 登录策略与 CIDR 白名单）。
- **衔接前置设计文档**：[`docs/core-infrastructure-design.md`](core-infrastructure-design.md)、[`docs/common-base-design.md`](common-base-design.md)、[`docs/http-governance-and-seams-design.md`](http-governance-and-seams-design.md)、[`docs/auth-rbac-and-config-design.md`](auth-rbac-and-config-design.md)。
- **对应基线提交**：`20d1c6a` — `feat(user,auth,api): implement core user domain, RBAC, security audit, and OpenAPI contracts`（72 个文件，+11964 / -448）。

> **事实口径**：本文所有模块签名、DTO 字段、SQL 事务行为、路由档位与验证数字均以 `20d1c6a` 提交快照为准，可用 `git show 20d1c6a:<path>` 复核。Group B（`notice`、`issue`、`system_config` 管理、头像/站点图上传）在 `20d1c6a` 时尚未实现，本文不描述、也不引用其后续未提交代码。

---

## 1. 架构边界与 Deep Module 定位

### 1.1 职责切分：机制在 `rhenium-auth`，业务在 `rhenium-user`

| 层次 | Crate | 是否连数据库 | 职责 |
| --- | --- | --- | --- |
| 安全机制底座 | `rhenium-auth` | 否（仅 Redis） | 密码哈希与迁移、`SessionStore` 单点会话、`LoginGuard` 限流锁定、`PolicyGuard` 与权限码、`CurrentUser`/`OptionalUser` 提取器与路由中间件 |
| 身份业务域 | `rhenium-user` | 是（PostgreSQL + Redis） | 登录/注册/登出编排、个人资料与改密、公开资料与排行、后台用户与 RBAC 管理、在线会话、登录审计、IP 登录策略 |
| 进程装配 | `rhenium-api` | 是 | 四档路由装配、`AppState` 子状态注入、OpenAPI 注册、HTTP 治理 |

关键约束：`rhenium-user` **不依赖** `rhenium-api`，也不依赖任何兄弟业务域 crate；它只通过 `FromRef<S>` 声明自己需要哪些子状态。这条边界让 `rhenium-user` 可以被独立测试，也让主入口保持"一次装配"。

### 1.2 内部垂直切片与深模块

```
backend/crates/rhenium-user/src/
├── lib.rs        # 外部 Seam：auth_public_routes / user_public_routes / user_authenticated_routes / admin_routes
├── auth/         # mod.rs（登录、注册、登出、Cookie 构造、auth.policy 读取）+ dto.rs
├── profile/      # mod.rs（/me 读写、改密、首次设密、公开资料、全局排行）+ dto.rs
├── admin/        # mod.rs（路由与权限门）+ service.rs（列表/创建/批量导入/更新）+ import.rs（随机口令）+ dto.rs
├── rbac/         # mod.rs（角色、角色权限、角色成员、多角色替换、权限清单）+ service.rs + dto.rs
├── security/     # mod.rs（在线会话、登录日志、IP 策略与批量导入）+ service.rs + service_tests.rs + dto.rs
├── ip_policy.rs  # 纯策略模块：规范 CIDR 解析/匹配、私网判定、实时过期评估（零 I/O）
├── audit.rs      # 单一 Locality：operation_log 与 login_log 写入助手
├── shared.rs     # 跨切片纯逻辑：资料字段白名单与校验、邮箱/学号归一化、sysadmin 并发守卫、缓存/吊销判定
└── dto_tests.rs  # 内嵌 DTO 契约单测（经 #[path] 挂载）
└── sysadmin_lock_tests.rs  # sysadmin 并发守卫单测（5 条 live-PG 用例标 #[ignore]）
```

与归档 `design.md` 早期草案的差异：草案按"一文件一模块"（`auth.rs`、`profile.rs`、`admin.rs`…）规划，实际落地改为**子业务垂直目录**（`auth/`、`profile/`、`admin/`、`rbac/`、`security/` 各带 `mod.rs`、`dto.rs`、必要时 `service.rs`）。这符合 `AGENTS.md`"业务 Crate 内部按子业务能力垂直拆目录演进"的要求，也让路由层（薄）与事务层（厚）分开：`mod.rs` 只做提取器、权限门与服务调用，事务与 SQL 落在 `service.rs`。

路由工厂声明的子状态（`lib.rs`）：

| 工厂 | 需要的 `FromRef` 子状态 |
| --- | --- |
| `auth_public_routes<S>()` | `PgPool`、`SessionStore`、`LoginGuard`、`PasswordPolicyConfig`、`SessionConfig` |
| `user_public_routes<S>()` | `PgPool`、`CacheClient` |
| `user_authenticated_routes<S>()` | `PgPool`、`CacheClient`、`SessionStore`、`PasswordPolicyConfig`、`SessionConfig` |
| `admin_routes<S>()` | `PgPool`、`CacheClient`、`SessionStore`、`PasswordPolicyConfig` |

`lib.rs` 内嵌的 `route_seam_requires_only_its_declared_substates` 用最小 `MinimalAdapter`（只含 `PgPool` + `CacheClient`）实例化 `user_public_routes`，把"少声明一个子状态就编译失败"变成编译期约束。

### 1.3 三视图 DTO 隔离（编译期防泄漏）

| 视图 | DTO | 字段边界 | 出口 |
| --- | --- | --- | --- |
| 公开视图 | `PublicUserProfileDto` | `id`、`username`、`nickname`、`avatar_url`、`profile`（白名单四字段）、`roles`、`stats`、`created_at` | `GET /api/users/{id}`，并原样进入 `RedisKey::UserProfile` 缓存 |
| 本人视图 | `CurrentUserDto` | 公开视图全部 + `email`、`student_no`、`expire_at`、`password_initialized`、`perms`、`updated_at` | `GET /api/users/me` |
| 管理视图 | `AdminUserDto` | 本人视图中的身份与资料字段（`email`、`student_no`、`expire_at`、`password_initialized`、`created_at`、`updated_at`）+ `is_disabled`、`last_login_at`、`roles`；**不含** `perms` 与 `stats` | `GET/POST/PUT /api/admin/users*` |

三个 DTO 之间**没有** `From` 互转，公开视图不是"本人视图去掉字段"的运行时裁剪，而是独立结构体；因此新增私有字段时不可能因忘记过滤而泄漏。`UserProfileFields`（`school`/`major`/`real_name`/`signature`）本身也带 `#[serde(deny_unknown_fields)]`，且 `from_stored` 只按这四个键投影旧 JSON，其余键一律丢弃。

---

## 2. 核心架构决策汇总表

| 决策项 | 最终方案 | 设计理由 |
| --- | --- | --- |
| 会话交付 | **纯 `HttpOnly; SameSite=Lax` Cookie**：`Set-Cookie: Authorization=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=<ttl>[; Secure]`；登录 JSON 只返回用户摘要，**永不返回原始 Token** | Token 对前端 JS 不可见，XSS 无法直接窃取会话；`cookie_secure` 由 `[auth.session].cookie_secure`（`AUTH_SESSION_COOKIE_SECURE`，默认 `false`）控制，HTTP 开发可用、HTTPS 生产开启 `Secure`；`SameSite=Lax` 在保留顶级导航体验的同时阻断跨站携带 |
| 三视图隐私隔离 | 公开 / 本人 / 管理三套独立 DTO，无互转 | 把"哪些字段能出网"变成类型系统问题而非代码评审问题；公开视图与缓存载荷同构，缓存读路径无法返回私有字段（消除旧实现 profile IDOR） |
| 用户删除策略 | **永久禁用**：不提供任何删除端点，账号通过 `is_disabled` 或 `expire_at` 失效；同时删除 `user:delete`/`problem:delete`/`contest:delete` 权限码（6 角色 + 34 权限） | 判题记录、提交、榜单对用户存在强引用，物理删除会破坏历史可追溯性与统计一致性；权限码同步移除避免"有权限但无端点"的悬空授权 |
| 多角色与 `sysadmin` 层级 | 角色集合**整体替换**（先 `DELETE` 再批量 `INSERT`）；仅 `sysadmin` 可授予/撤销 `sysadmin`/`admin`；禁止移除最后一名有效 `sysadmin`；并发安全靠 **`role` 行锁**串行化 | 替换式语义让"多角色"保持幂等，避免增量 diff 的并发覆盖；`SELECT id FROM role WHERE code='sysadmin' FOR UPDATE` 提供一个**所有账号/角色变更共享的稳定行锁**，把散落在不同用户行上的竞争收敛到单一串行点，从根上避免 A 锁用户 1→角色、B 锁角色→用户 1 的交叉等待 |
| IP 登录策略 | 每用户 `user_ip_strategy`（`ipv4_mode`/`ipv6_mode`/`ip_scope`/`is_enabled`/`expire_at`）+ `user_ip_whitelist` 规范 CIDR；登录时实时评估，`expire_at <= now` 立即视为失效 | 旧实现依赖日切任务清理过期策略，存在"过期未清理即继续生效"的窗口；实时评估把正确性放在读取路径上，不依赖后台任务；`::ffff:a.b.c.d` 统一归一化为 IPv4 再判定，避免双栈映射绕过私网/白名单判断 |
| 登录审计 | `login_log` 记录**每一次**登录结果（成功 / 凭据错误 / 被 IP 策略拦截），游标分页（`id DESC`）+ 当日 UTC 成功/失败计数；**无 `ip2region` 依赖**，原样返回 `ip` 与 `user_agent` | 登录日志是安全事件的唯一事实来源，失败与被拦截尝试同样必须留痕；游标分页在持续写入的日志表上比 OFFSET 稳定；去掉离线 geo-IP 依赖可减少 Cargo 供应链面，地域信息留给前端或后续数据管道 |
| 契约边界 | OpenAPI（`utoipa`）是 HTTP 契约唯一权威，27 条用户域操作全部注册；`ts-rs` 仅导出非 HTTP 跨边界类型（`UserId`、`AuthSession`、`ErrorCode`、`JudgeTaskMessage`、`ApiResponse`、`PageData` 等） | 避免同一 DTO 出现两份前端来源；本次同时删除了旧的 `contracts/ts/UserProfileDto.ts`，把 HTTP DTO 收敛到 OpenAPI 生成的 `schema.d.ts` |

---

## 3. 核心流程

### 3.1 登录全链路

```mermaid
flowchart TD
    Req["POST /api/auth/login<br/>username + password"] --> Norm["用户名 trim + ASCII 小写<br/>空值/超长直接 400 并写 login_log"]
    Norm --> Guard["LoginGuard<br/>IP 固定窗口限速 + 账号失败锁定"]
    Guard -->|"超限"| LogFail["写 login_log（failure_reason）<br/>返回 429 / 403"]
    Guard --> Lookup["SELECT user_account<br/>WHERE username=$1"]
    Lookup -->|"不存在"| Bump["record_login_failure + login_log<br/>401 AUTH_INVALID_CREDENTIALS"]
    Lookup --> Verify["verify_password<br/>Argon2id / BCrypt / MD5 兼容"]
    Verify -->|"Invalid"| Bump
    Verify -->|"VerifiedNeedsRehash"| Rehash["UPDATE password_hash<br/>WHERE id=$1 AND password_hash=$2<br/>（CAS 防并发覆盖）"]
    Verify --> Active{"is_disabled 或 expire_at 已过期"}
    Active -->|"是"| LogLock["login_log + 403 AUTH_ACCOUNT_LOCKED"]
    Active --> Policy["load_ip_policy + evaluate_ip_login_policy<br/>实时 is_enabled 与 expire_at 判定"]
    Policy -->|"拒绝"| LogIp["login_log + 403 AUTH_IP_BLOCKED<br/>不计入密码失败次数"]
    Policy --> Grant["load_role_badges + load_permissions<br/>组装 AuthSession（含 login_ip / login_at）"]
    Rehash --> Active
    Grant --> Issue["SessionStore.issue_session<br/>Lua 单点签发：踢掉旧 Token"]
    Issue --> Cookie["Set-Cookie: Authorization=...; HttpOnly; SameSite=Lax<br/>JSON 仅返回用户摘要，无 raw token"]
    Cookie --> Clear["clear_login_failures + login_log(is_success=TRUE)"]
```

两个易错点在此显式收口：

- **IP 拦截不计入密码失败锁定**：`evaluate_ip_login_policy` 失败时直接返回 `AuthIpBlocked`，不调用 `record_login_failure`，避免攻击者用错误来源 IP 把正常用户"锁死"。
- **重哈希是 CAS 更新**：`UPDATE ... WHERE id=$1 AND password_hash=$2` 只在库中仍是刚才验证过的旧值时写入，并发登录不会互相覆盖成不同盐的哈希。

### 3.2 `sysadmin` 并发防护与会话即时吊销

```mermaid
sequenceDiagram
    autonumber
    participant A as 管理员请求 A
    participant B as 管理员请求 B
    participant S as service（admin / rbac）
    participant P as PostgreSQL
    A->>S: 禁用账号 / 移除 sysadmin 角色
    B->>S: 并发执行同类变更
    S->>P: BEGIN
    S->>P: SELECT id FROM role WHERE code='sysadmin' FOR UPDATE
    Note over S,P: 稳定行锁作为全局串行点，先锁 role 再锁 user
    B->>P: 同一 role 行等待
    S->>P: SELECT ... FROM user_account WHERE id=$1 FOR UPDATE
    S->>P: active_sysadmins() 独立语句读取已提交成员
    alt 仍存在其他有效 sysadmin
        S->>P: UPDATE user_role / user_account + INSERT operation_log
        S->>P: COMMIT
        S-->>A: 200
        S->>S: invalidate UserProfile + revoke_user_sessions
        B->>P: 获得 role 锁后重新判定
    else 目标就是最后一名有效 sysadmin
        S->>P: ROLLBACK
        S-->>A: 400 至少保留一个有效的系统管理员
    end
```

锁协议的三条不变量（`shared.rs` 注释即规格）：

1. **锁序固定**：任何账号/角色变更都先 `lock_sysadmin_role`（`role` 行），再锁目标 `user_account` 行（按 `id` 排序），不存在"先用户后角色"的路径，因此不会形成环。
2. **目标没有角色也要有锁**：即使目标用户当前无任何角色，也照样走同一把 `role` 行锁，避免"无角色路径绕过串行化"。
3. **判定在锁后单独读**：`active_sysadmins()` 是在拿到锁之后**单独一条语句**执行的，READ COMMITTED 下才能看见前一个持锁者已提交的成员变化；若把判定塞进同一条 JOIN，会读到旧快照。

### 3.3 27 条用户域操作在四级路由树中的挂载

```mermaid
flowchart TD
    API["rhenium-api build_router"] --> PUB["public 档（无中间件）"]
    API --> AUTH["authenticated 档<br/>require_auth_middleware"]
    API --> MON["admin_monitor 档<br/>require_auth + monitor:view"]

    PUB --> P1["/api/auth/{login,register,logout}"]
    PUB --> P2["/api/users/rank、/api/users/{id}"]
    PUB --> P3["/health、/api-docs/openapi.json、problem/contest ping"]

    AUTH --> U1["/api/users/me*<br/>（含 me/password、me/password/first）"]
    AUTH --> U2["/api/admin/*<br/>每组自带 require_permission 门"]
    AUTH --> U3["/api/submission/*"]

    U2 --> G1["/api/admin/users* → user:view:all / user:create / user:update"]
    U2 --> G2["/api/admin/roles* → role:view 前缀 / role:view:all / role:update"]
    U2 --> G3["/api/admin/users/{id}/roles → role:assign"]
    U2 --> G4["/api/admin/permissions → perm:view"]
    U2 --> G5["/api/admin/online-users* → online:view / online:delete"]
    U2 --> G6["/api/admin/login-logs* → login_log:view"]
    U2 --> G7["/api/admin/*ip-strateg* → whitelist:view / whitelist:manage"]

    MON --> M1["/api/admin/monitor/* → monitor:view"]
```

要点：`rhenium-user` 的管理路由**不进** `admin_monitor` 档，而是统一挂到 `authenticated` 档，再由 `admin/mod.rs`、`rbac/mod.rs`、`security/mod.rs` 各自用 `gated_permission(router, perm::*)` 在**路由组级别**叠加 `require_permission_middleware`。这样：

- 未登录一律先得到 401（认证层在档位外层），已登录但权限不足才得到 403；
- 权限颗粒度跟随 `perm::` 常量，新增端点只需声明一次常量；
- `GET /api/admin/roles` 用**前缀**门 `role:view`，使 `role:view:all` 也自然通过（`PolicyGuard::has_permission_prefix` 的 `:` 边界规则），避免为两种查看权限挂两次中间件。

---

## 4. 27 条接口全景矩阵

用户域共 **27 个操作 / 23 条路径**（同一路径的 GET+PUT 合并计数为 2 个操作）。"档位"中的 `auth` 表示 `authenticated` 档；管理路由的权限门来自路由组级 `route_layer`，handler 内还有一次 `PolicyGuard::require_permission` 双保险。

| # | 档位 | 方法 | 路径 | 权限 / 守卫 | 事务、缓存与审计 |
| --- | --- | --- | --- | --- | --- |
| 1 | public | POST | `/api/auth/login` | `LoginGuard`（IP + 账号） | 无长事务；CAS 重哈希；Lua 签发会话；`login_log` 每次必写；`Set-Cookie` |
| 2 | public | POST | `/api/auth/register` | `system_config('auth.policy')` | 单事务：`user_account` + `user_statistics` + `user_role(user)`；返回 201，不发 Cookie |
| 3 | public | POST | `/api/auth/logout` | 幂等（读 Cookie/Bearer） | Lua 删 Token 与索引；`Set-Cookie` 清空（`Max-Age=0`） |
| 4 | public | GET | `/api/users/rank` | 无 | `RedisKey::UserRankPage` 缓存（仅默认 `page_size` 走缓存） |
| 5 | public | GET | `/api/users/{id}` | 无 | `RedisKey::UserProfile` 缓存；只返回 `PublicUserProfileDto` |
| 6 | auth | GET | `/api/users/me` | `CurrentUser` | 只读；聚合角色、权限、统计与全局名次 |
| 7 | auth | PUT | `/api/users/me` | `CurrentUser`；改昵称需 `user:update:nickname` | 事务内 `SELECT ... FOR UPDATE` 读旧值→校验→更新；提交后 `invalidate UserProfile` |
| 8 | auth | PUT | `/api/users/me/password` | `CurrentUser` | 事务内校验旧密码并写新 Argon2id；提交后 `revoke_user_sessions` + 清 Cookie |
| 9 | auth | PUT | `/api/users/me/password/first` | `CurrentUser` 且 `password_initialized = false` | 同事务模板；**不吊销**当前会话（保留 TTL），已初始化则 400 |
| 10 | auth | GET | `/api/admin/users` | `user:view:all` | 只读；`ILIKE` 关键词（转义 `\`、`%`、`_`）+ 批量取角色与最近成功登录时间 |
| 11 | auth | POST | `/api/admin/users` | `user:create` | 单事务：`user_account` + `user_statistics` + `user_role(user)` + `operation_log` |
| 12 | auth | POST | `/api/admin/users/import` | `user:create` | 单事务：`UNNEST` 批量插入 + 统计 + 默认角色 + 单条 `operation_log`；重复用户名整体 409 |
| 13 | auth | PUT | `/api/admin/users/{id}` | `user:update` + 层级守卫 | `role` 行锁 → 目标行锁 → 最后 sysadmin 守卫；`operation_log`；提交后失效缓存并按结果吊销会话 |
| 14 | auth | GET | `/api/admin/roles` | `role:view`（前缀，`role:view:all` 亦可） | 只读；非提升视图隐藏 `sysadmin`/`admin` 两行 |
| 15 | auth | GET | `/api/admin/roles/{id}/permissions` | `role:view:all` | 只读；角色不存在返回 404 `RoleNotFound` |
| 16 | auth | PUT | `/api/admin/roles/{id}/permissions` | `role:update` | 事务：锁角色行、拒绝改 `sysadmin`、校验权限全部有效、全量删插 + `operation_log`；提交后批量失效缓存并逐个吊销受影响用户会话 |
| 17 | auth | GET | `/api/admin/roles/{id}/users` | `role:view:all` | 只读分页 |
| 18 | auth | PUT | `/api/admin/users/{id}/roles` | `role:assign` + 层级守卫 | `role` 行锁 → 目标行锁 → 最后 sysadmin 守卫；全量替换 `user_role` + `operation_log`；提交后失效缓存 + 吊销目标会话 |
| 19 | auth | GET | `/api/admin/permissions` | `perm:view` | 只读；仅 `is_enabled=TRUE`，共 34 条 |
| 20 | auth | GET | `/api/admin/online-users` | `online:view` | ZSET：`ZREMRANGEBYSCORE -inf now` → `ZCARD` → `ZREVRANGE WITHSCORES` → `MGET` 取会话；跳过消失/损坏项 |
| 21 | auth | DELETE | `/api/admin/online-users/{user_id}` | `online:delete` | Redis 吊销 + 事务写 `operation_log` |
| 22 | auth | GET | `/api/admin/login-logs` | `login_log:view` | 游标分页（`id DESC`），可按 `username`/`ip`（转义 `ILIKE`）与 `is_success` 过滤 |
| 23 | auth | GET | `/api/admin/login-logs/stats` | `login_log:view` | `COUNT(*) FILTER` 统计 UTC 当日成功/失败 |
| 24 | auth | GET | `/api/admin/users/{id}/ip-strategy` | `whitelist:view` | 只读；无策略时返回 `ALLOW_ALL/ALL/未启用` 默认视图 |
| 25 | auth | PUT | `/api/admin/users/{id}/ip-strategy` | `whitelist:manage` | 事务：锁用户行 → upsert 策略 → 全量替换白名单 → `operation_log` |
| 26 | auth | POST | `/api/admin/ip-strategies/import/parse` | `whitelist:manage` | **只读预检**：逐行给出规范 CIDR、用户是否存在、重复与格式错误，不落库 |
| 27 | auth | POST | `/api/admin/ip-strategies/import` | `whitelist:manage` | 事务：按 `id` 批量锁用户 → 批量 upsert 策略 → 全量替换白名单 → `operation_log` |

### 4.1 数据表归属

| 表 | 写入归属（本次实现） | 读取方 |
| --- | --- | --- |
| `user_account` | `auth`（注册、重哈希）、`profile`（资料、改密）、`admin`（创建/导入/更新） | 全域 |
| `user_statistics` | `auth`/`admin`（建号时插入一行，后续由判题链路维护） | `profile`、`rank`、`admin` 列表 |
| `role` / `permission` / `role_permission` | `rbac`（角色权限替换）；其余由 `db/seed/001_init_rbac_languages.sql` 幂等种子维护 | `rbac`、`auth`（登录装载 perms）、`admin`（层级判定） |
| `user_role` | `auth`/`admin`（默认 `user` 角色）、`rbac`（多角色替换） | `auth`、`rbac`、`admin` |
| `user_ip_strategy` / `user_ip_whitelist` | `security`（单用户与批量导入） | `auth`（登录实时评估，只读） |
| `login_log` | `auth`（每次登录尝试都写） | `security`（明细与统计）、`admin`（最近登录时间） |
| `operation_log` | `admin`、`rbac`、`security`（与业务变更**同事务**） | Group A 无读取端点，留给后续运营审计页 |

### 4.2 纯策略模块 `ip_policy.rs`

| 能力 | 规则 |
| --- | --- |
| 规范 CIDR | 裸 IPv4 → `/32`、裸 IPv6 → `/128`；前缀超界拒绝；`addr & !mask != 0`（主机位非零）拒绝，如 `192.168.1.5/24` → `ValidationFailed` |
| 双栈归一 | 所有入口先 `to_canonical()`：`::ffff:10.1.2.3` 归一为 `10.1.2.3`，再判私网与白名单，防止映射地址绕过 |
| 私网判定 | IPv4：loopback、RFC1918、link-local、CGNAT `100.64/10`；IPv6：`::1`、ULA `fc00::/7`、link-local `fe80::/10` |
| 白名单 | 单用户最多 200 条；解析后按 `IpCidr` 去重（`HashSet`） |
| 评估顺序 | 策略非 live（未启用或 `expire_at <= now`）→ 放行；否则先 `ip_scope`（ALL/PRIVATE_ONLY/PUBLIC_ONLY），再按地址族取 `ipv4_mode`/`ipv6_mode`（ALLOW_ALL/DENY_ALL/WHITELIST）→ 拒绝则 `AuthIpBlocked` |
| 缺 IP 处理 | 仅当 live 策略确实构成限制（scope 非 ALL 或任一模式非 ALLOW_ALL）时拒绝，否则放行 |

---

## 5. 验证基线与已知未覆盖项

### 5.1 归档验收基线（`20d1c6a`）

| 门禁 | 结果 | 证据 |
| --- | --- | --- |
| `cargo test --workspace --locked` | **190 passed / 0 failed / 5 ignored** | 本次在 `git archive 20d1c6a` 纯净副本上离线复跑确认 |
| `make fmt-check` | 通过 | 同一副本 `cargo fmt --all -- --check` 通过 |
| 前端检查与单测 | `vp check` 通过、`vp test` 1 条通过 | 归档验收记录 |
| 契约一致性 | `./scripts/verify-contracts.sh` 6/6 零漂移 | 归档验收记录（OpenAPI、ts 绑定、前端 `schema.d.ts` 只读比对） |
| OpenAPI 规模 | **31 operations / 72 schemas / 0 悬空 `$ref`**，其中 27 个操作属于用户域 | 本次直接解析已提交的 `contracts/openapi.json` 复核 |
| `cargo deny check all` / `cargo audit` | 0 漏洞、0 告警、0 豁免；advisory-db 快照 rev `35cac1c5054654c38bccc4e77818412dd03f1f3d` | 归档验收记录（离线快照检查） |
| `make openspec-validate` | 13/13 能力规格通过 | 快照含 13 个 `openspec/specs/*` 目录 |
| `make openspec-archived` | 4/4 归档变更通过 | 快照含 4 个 `openspec/changes/archive/*` 目录 |

### 5.2 已知未覆盖项（不得表述为已解决）

1. **5 条 `#[ignore]` 的真实 PostgreSQL 并发测试**：全部位于 [`backend/crates/rhenium-user/src/sysadmin_lock_tests.rs`](../backend/crates/rhenium-user/src/sysadmin_lock_tests.rs)，忽略原因统一为 `requires an explicitly configured disposable PostgreSQL DATABASE_URL`。因此"两个并发事务争抢 `sysadmin` 行锁"这一行为**只有编译期与纯逻辑覆盖，没有在本机真实数据库上跑过**；`shared.rs` 的 `active_sysadmins` / `require_another_active_sysadmin` 单测只验证判定函数本身。
2. **离线环境未执行真实运行时联调**：本阶段全部验证为离线单测 + `oneshot` 路由测试，未启动 PostgreSQL / Redis / Docker 全栈；SQL 语义（`FOR UPDATE`、`UNNEST WITH ORDINALITY`、`COUNT(*) FILTER`、`ILIKE ... ESCAPE`）依赖归档验收时的环境，本次复跑只覆盖编译与断言层。
3. **既有基础设施安全债务未变**：`go-judge` 仍为 `privileged: true` 且开发栈仍发布 `5050:5050`；`rhenium-judger` 的 `/internal/compile-*` 仍是无应用鉴权的占位路由；`JudgeTaskMessage` 仍留在 OpenAPI `components.schemas` 中。这些均属前序阶段债务，本阶段未触碰、也未宣称修复。
4. **Group B 尚未实现**：`notice`、`issue`/`issue_comment`、`system_config` 管理 CRUD、头像与站点图上传均不在 `20d1c6a` 中，对应的 `notice:*`、`issue:*`、`system_config:*` 权限码当前**只有授权定义、没有消费端点**。

---

## 6. 后续接入清单（Group B 与判题链路）

1. **新增端点**：在 `rhenium-user` 内新建或扩展现有子切片，`mod.rs` 只做提取器 + `gated_permission` + 调服务；事务与 SQL 落 `service.rs`。
2. **新增权限**：在 `rhenium-auth::perm` 加常量，同步 `db/seed/001_init_rbac_languages.sql` 的 `permission` 行与角色绑定，`rbac_seed_contains_all_declared_roles_and_permissions` 会自动校验一致性。
3. **新增契约**：给 handler 补 `#[utoipa::path]`（受保护端点写 `security(("bearer_auth" = []), ("cookie_auth" = []))`），在 `openapi.rs` 的 `paths(...)` 与 `components(schemas(...))` 注册，再跑 `make sync-contracts` + `./scripts/verify-contracts.sh`。
4. **涉及账号状态或授权变更**：必须复用 `lock_sysadmin_role` → 目标行锁 → `active_sysadmins` 的顺序，并在提交后按需 `invalidate_many(UserProfile)` 与 `revoke_user_sessions`。
5. **涉及真实并发验证**：为 `sysadmin_lock_tests.rs` 配置一次性 PostgreSQL 后取消 `#[ignore]`，把"最后一名 sysadmin 不可移除"从纯逻辑验证提升为数据库级验证。