# Unit A3 独立审计：`rhenium-auth` 密码、会话、登录防护、RBAC 与中间件

## 结论先行

**`FINAL_CHANGES_REQUESTED` · Unit A3 · 第 1 轮。**

本轮发现 **2 项 P1、2 项 P2**。P1 是：

1. `AuthSession` 作为内部服务端会话对象，被显式导出到公开 TS/OpenAPI 契约；
2. 登录验证入口没有在进入 Argon2/bcrypt/遗留哈希校验前限制密码输入长度，攻击者可以反复提交接近 HTTP body 上限的超长密码，持续占用 `spawn_blocking` 线程和密码验证 CPU。

现有 36 项 `rhenium-auth` 测试和 Clippy 全绿，未覆盖这两个边界。当前结论不批准 A3；需要返修后重新双轴初审和终审。

## 审计头与版本

- 项目 / 单元：`backend-full-audit` / Unit A3。
- 仓库：`/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`。
- 基线与待审版本：`master @ d408302feb429ae2f17a086308963c83c4556fef`。
- 工作区：`## master...origin/master`，干净。
- Unit A3 内容摘要：`d7d7e382168b06a414aa923514fa3cea52c13d6ab7a1a8a56bbee9a1a0f6fa15`，审计期间未改变。
- 范围：`backend/crates/rhenium-auth` 指定 11 个文件；按需核查 `rhenium-infra` cache/config、API OpenAPI/middleware、`rhenium-user` 登录/改密/RBAC 接缝及生成物。
- 本轮没有修改仓库、OpenSpec、契约或测试。

## 阻塞问题

### A3-独审-01 · P1 · 内部 `AuthSession` 泄露到 TS/OpenAPI 公开契约

- **依据与位置**｜`backend/crates/rhenium-auth/src/lib.rs:29–40` 对 `AuthSession` 派生 `ToSchema`、`TS` 和 `#[ts(export)]`；`backend/apps/rhenium-api/src/openapi.rs:190` 显式把 `AuthSession` 加入 OpenAPI components；生成物中存在 `contracts/ts/AuthSession.ts` 和 `contracts/openapi.json` 的 `AuthSession` schema。
- **契约依据**｜`docs/auth-rbac-and-config-design.md:172` 明确约定：会话内容 `user_id`、`username`、`roles`、`perms` 只存在服务端存储，客户端仅持有不透明 token。`AuthSession` 是认证中间件和 Redis payload 的内部对象，不是公开 API DTO。
- **触发路径与实际结果**｜任何客户端或 API 使用者可从 OpenAPI/TS 契约获知内部会话对象字段，包括角色、权限和登录 IP/时间。即使当前没有 handler 直接返回 `AuthSession`，把它注册为公开 schema 仍扩大了公开契约，且会让未来误用该类型看起来是受支持的外部响应。此问题为静态确认，未把它误报为当前已有接口返回泄漏。
- **影响**｜违反内部契约隔离，暴露权限结构与登录审计元数据的 schema；角色/权限字段变更会被错误视为公开 API 兼容责任。若某处误返回该类型，风险立即升级为真实信息泄漏。
- **修正目标**｜`AuthSession` 只能作为内部 Rust/Redis/请求扩展类型使用，不出现在 OpenAPI 或 `contracts/ts/`。
- **参考改进方案**｜移除 `AuthSession` 的 `ToSchema`、`TS`、`#[ts(export)]` 派生；从 `backend/apps/rhenium-api/src/openapi.rs` 的组件列表删除 `AuthSession`。保留 `Serialize/Deserialize`，因为 Redis 会话存储仍需要。公开接口继续使用 `LoginUserDto`、`CurrentUserDto` 等专用 DTO。执行只读契约验证并检查生成物差异，禁止手改生成物代替源代码修复。
- **关闭条件**｜`contracts/openapi.json` 与 `contracts/ts/` 不再包含 `AuthSession`；API OpenAPI 生成和 `make verify-contracts` 通过；Redis session JSON round-trip 与认证中间件测试仍通过；公开 DTO 仍包含所需用户信息但不包含内部权限快照/登录审计字段，除非某个独立规格明确要求。

### A3-独审-02 · P1 · 登录入口未在密码验证前限制超长输入

- **依据与位置**｜`backend/crates/rhenium-user/src/auth/mod.rs:157–171` 查询账户后直接调用 `verify_password(request.password.clone(), account.password_hash.clone())`；`backend/crates/rhenium-auth/src/password.rs:80–109` 对传入字符串直接 `spawn_blocking` 执行 Argon2/bcrypt/遗留哈希校验。`password.rs:30–52` 的强密码策略只在注册、改密等写入路径调用，不在登录验证前调用。
- **触发路径与实际结果**｜构造登录请求时，密码字段可以接近 API 默认 `HTTP_MAX_BODY_BYTES = 2 MiB`，但在用户名存在的情况下仍会进入 blocking 线程的密码校验。Argon2 验证将读取完整输入；重复请求可占满 Tokio blocking pool，放大认证端点 CPU/线程资源消耗。当前未进行负载压测；这是由调用链确定的资源耗尽风险。
- **影响**｜未登录用户可通过认证端点制造 CPU/线程压力，影响正常登录和 API 可用性。即使失败最终返回统一凭据错误，代价已在密码验证之前发生。该风险与规范清单明确要求的“超长密码 DoS 防护”直接相关，定 P1。
- **修正目标**｜密码验证前对原始输入执行廉价、统一、与策略一致的上限检查；超长请求必须在 Argon2/bcrypt/MD5 验证和 `spawn_blocking` 之前结束，且不泄露账号是否存在。
- **参考改进方案**｜在登录 handler 查询用户前或至少调用 `verify_password` 前，使用全局安全上限（不超过 `PasswordPolicyConfig.max_len` 和 128 字节）拒绝超长输入，返回与错误凭据一致的通用 `AuthInvalidCredentials`，并记录有界审计事件。更稳妥的实现是在请求 DTO/handler 层限制 UTF-8 字节长度，再在 password module 暴露廉价 `is_verification_input_bounded` 或让 `verify_password` 自身对最大字节数 fail-fast；不要把强密码“必须含数字/字母”规则用于登录，以免改变遗留账户登录兼容性。保留真正密码校验只在已通过上限后进入 `spawn_blocking`。
- **备选方案**｜把认证请求 body limit 单独收紧到远低于全局上传上限；这只能限制 HTTP 层，无法保护模块被其他调用者直接传超长字符串，因此仍建议 password module 自身兜底。
- **关闭条件**｜对 64、65、128、129 字节及接近 HTTP body 上限的 ASCII 密码做测试：超限调用不进入哈希验证，返回统一凭据失败；合法长度仍支持 Argon2/bcrypt/MD5 及 rehash。补一个调用计数或替身测试证明 `spawn_blocking` 前已拒绝，并以小型并发基准确认不产生验证线程堆积。

## 非阻塞问题

### A3-独审-03 · P2 · 同名 Cookie 的选择未显式定义

- **位置**｜`backend/crates/rhenium-auth/src/middleware.rs:98–123`：遍历多个 Cookie header 和单 header 内的多个 `Authorization`，使用 `find_map` 选第一个非空值。
- **观察**｜当前是确定性“首值优先”，并且 Bearer header 优先于 Cookie；无效 Bearer 不会回退到有效 Cookie，这一 fail-closed 组合已有测试。多个同名 Cookie 的顺序由客户端/代理构造，不应成为认证选择的隐式策略；攻击者无法由此获得另一个用户会话，但可造成选择歧义或可用性问题。
- **参考改进方案**｜规定同名 Cookie 出现多个时拒绝请求，或只接受一个规范 Cookie；保留“任意 Authorization header 存在时 Bearer 优先且无效不回退”的 fail-closed 行为。增加多 header、多同名 Cookie、空 Bearer+有效 Cookie、无效 Bearer+有效 Cookie 的表驱动测试。
- **关闭条件**｜选择规则在文档、测试和实现一致；畸形重复凭据不会静默选择攻击者可控的任一值。

### A3-独审-04 · P2 · `rhenium-infra` 中两个旧会话更新接口疑似无生产调用

- **位置**｜`backend/crates/rhenium-infra/src/cache/client.rs:473–520` 的 `renew_token_if_needed`、`update_token_user_keep_ttl`；现行 `rhenium-auth/src/session.rs:245–278` 使用自己的原子 Lua 续期，`session.rs:388–423` 使用 `SET XX KEEPTTL`，未检索到这两个 infra 方法的生产调用。全仓检索只见方法定义和测试/文档接缝。
- **影响**｜保留未使用的旧接口会造成两套会话续期语义并增加误调用风险；尤其 `update_token_user_keep_ttl` 只更新 token payload，不同步用户反向映射或在线 ZSET，若未来误用会破坏会话索引一致性。
- **参考改进方案**｜先由 A3/Unit A2 负责人确认是否有外部消费者或兼容 API 需求。无消费者则删除旧接口及其独立测试/文档；有消费者则迁移到 `SessionStore` 原子 API，并补 token、反向 user key、ZSET 和 TTL 的一致性测试。不要仅标记 deprecated 而保留两套可调用语义。
- **关闭条件**｜全仓无生产调用，旧接口删除后编译和 36 项认证测试/infra 测试通过；或保留时有明确消费者、行为契约和 Redis 集成测试。

## 已核验项目

### 密码

- `password.rs:13–17,59–78` 使用 Argon2id v1.3、随机盐、19,456 KiB/2/1 参数，异步 hash/verify 都经 `spawn_blocking`。新 hash 为标准 `$argon2id$` PHC 字符串。
- 兼容 `{argon2}`、标准 Argon2、`{bcrypt}`/`$2a$/$2b$/$2y$`、HustOJ/UJNOJ `{md5}` 和裸 32 位 hex MD5；遗留摘要比较使用 `subtle::ConstantTimeEq`，成功返回 `VerifiedNeedsRehash`。
- Argon2 当前参数判断将 prefixed `{argon2}` 一律标记 rehash，并要求 algorithm/id/version/params 达到当前下限；登录成功后 `rhenium-user/src/auth/mod.rs:198–208` 用条件 UPDATE 迁移 hash。未发现日志输出密码或 hash。
- 强密码策略按字节长度、ASCII graphic、字母和数字检查；配置范围由 `PasswordPolicyConfig` 限制 min>=8、max>=min、max<=128。非 ASCII 密码被拒绝，属于现行产品规则而非本轮新增缺陷；需在产品层确认是否要支持 Unicode。

### 会话

- token 在 `session.rs:553–556` 由 32 随机字节 URL-safe 无 padding 生成，约 256-bit；未把用户信息编码入 token。
- Redis issuance Lua 在单脚本中清除旧 token、反向 user key 与 ZSET，再写入新 token/反向映射/在线索引；logout/revoke_user_sessions 同样用 Lua owner/identity 检查。内存替身测试覆盖单登录、续期、过期、注销和撤销。
- `get_and_renew` 先读取 token，再以 Lua 检查 token 仍存在、TTL>0 后按阈值续期；`update_session_keep_ttl` 使用 `SET XX KEEPTTL`，不会复活不存在或已过期 key。真正的 Redis Lua/KEEPTTL 原子组合本轮未在线验证。
- 在线列表使用 ZREMRANGEBYSCORE、ZREVRANGE、MGET，不使用 KEYS；返回剩余 TTL 和登录元数据。缓存键与 TTL 通过 A2 的 `RedisKey` registry 集中管理。

### 登录防护

- login guard 的 Redis IP 计数使用同一 Lua 脚本 `INCR` 并仅首增设置 EXPIRE；账号失败计数每次失败刷新窗口，成功清零。空 IP 显式报内部错误；登录 handler 在缺少 `client_ip` 时跳过 IP bucket，并记录 warn，这是部署/中间件接缝风险，当前未提升为 P1。
- 用户名 `trim().to_ascii_lowercase()`，与用户注册规范化一致。错误账号也计失败次数，防止枚举后绕过账号锁定。
- 现有内存和 Redis 代码均按阈值拒绝；真实 Redis 并发窗口未实测。

### RBAC 与中间件

- `PolicyGuard::has_permission_prefix` 使用 `value == prefix` 或 `strip_prefix(prefix)` 后要求 suffix 以 `:` 开头，防止 `problem:edit`/`problem:editor` 这类边界混淆；sysadmin 明确 bypass；owner-or-permission 检查资源所有者或覆盖权限。
- middleware 缺少 AuthSession 时 CurrentUser/permission middleware fail closed；optional auth 将无效/过期 token 作为匿名继续。Bearer header 优先于 Cookie；invalid Bearer 不回退 Cookie。现有 36 项测试覆盖这些组合。
- Cookie 由 `rhenium-user/src/auth/mod.rs:45–59` 设置 HttpOnly、SameSite=Lax、Path=/、Max-Age；Secure 由已验证配置控制。CSRF 方案依赖 SameSite=Lax 和 Bearer alternative，A3 未发现比规格更强的 CSRF 约束缺口；实际跨站策略需 B1 与部署共同复核。
- seed/rbac 常量的 38 权限对齐已在 A1/A2 报告中核验，本轮未重新计数。

## 验证记录

### 亲自执行

1. 固定仓库：`git status --short --branch` 为 `## master...origin/master`，HEAD `d408302feb429ae2f17a086308963c83c4556fef`；指定 Unit A3 内容摘要 `d7d7e382168b06a414aa923514fa3cea52c13d6ab7a1a8a56bbee9a1a0f6fa15`。
2. 隔离副本实际执行：`CARGO_NET_OFFLINE=true cargo test --manifest-path backend/Cargo.toml -p rhenium-auth --all-features --locked`：36 passed，0 failed；`cargo clippy --manifest-path backend/Cargo.toml -p rhenium-auth --all-targets --all-features --locked -- -D warnings`：exit 0。首次复制缺少仓库 `db` 导致 include_str 编译失败，补齐 `db` 后重跑成功；这不是源代码失败。
3. 自定义边界测试：无效 Bearer + 有效 Cookie 返回 Bearer；重复同名 Cookie 选择首值；自定义 policy 的非 ASCII/字节边界测试通过现行拒绝规则。这些测试验证了现状，不是对 P1 修复的证据。
4. 全仓静态检索确认 `AuthSession` 出现在 `contracts/ts/AuthSession.ts`、`contracts/openapi.json` 和 `openapi.rs:190`，而设计文档要求会话字段仅服务端存储。检索确认 infra 两个旧会话接口没有生产调用。

### 未运行 / 边界

- 未连接真实 Redis；未在线验证 Lua issuance/renew/revoke、`SET XX KEEPTTL`、ZSET、登录计数并发。
- 未执行 API/用户全仓测试、契约重新生成或浏览器 Cookie 实测；不能把 Unit A3 离线全绿称为全链路认证通过。
- 未做超长密码负载压测；A3-独审-02 由调用链和已知 HTTP body 上限静态确认，建议宿主机补充验证但不应先压生产。
- 未执行数据库/消息/部署安全验证，交给后续单元和总发布审计。

## 验收结论与交还

- 阻塞项：A3-独审-01、A3-独审-02。
- 非阻塞项：A3-独审-03、A3-独审-04。
- 推荐返修顺序：先移除 AuthSession OpenAPI/TS 导出并验证契约；再在登录及 password module 双层限制超长输入；随后决定重复 Cookie 策略并清理/迁移旧 infra 会话接口。
- 修复后需要重新执行 36 项 auth 测试、Clippy、契约只读验证，并在宿主机用临时 Redis补验 session/login guard Lua 和 KEEPTTL；P1 关闭前不应归档或发布。
