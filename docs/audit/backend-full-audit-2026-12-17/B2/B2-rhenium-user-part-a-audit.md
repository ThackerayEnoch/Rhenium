# Unit B2（`rhenium-user` 子块 A）只读独立审计报告

## 代码终审 · Audit-B2 · 第 1 轮 · FINAL_CHANGES_REQUESTED

审计范围｜`master @ d408302feb429ae2f17a086308963c83c4556fef`，基线与待审对象相同；核心范围为交接列出的 `rhenium-user` 子块 A 26 个文件（含关联的规格与必要的 `rhenium-auth` / `rhenium-infra` 会话边界）。

版本｜仓库 `/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`；分支 `master`；HEAD `d408302feb429ae2f17a086308963c83c4556fef`；工作区开始审计时干净。内容快照经交接复核命令计算为 `245dac19f5382c81af0e040e81625ecbbd237522e26f9ba5224b5ff17be13eb2`。

结论依据｜发现一项条件触发的会话撤销安全缺口及一项明确违反用户导入默认行为规格的问题；两者均有可定位代码证据，故该版本不能终审通过。

### B2-独审-01 · P1 · Redis 会话撤销失败时，已提交的密码/账户/RBAC 变更仍留下可用旧会话
- 依据与位置｜`openspec/specs/user-auth-lifecycle/spec.md` 39–45 行要求普通改密撤销活动会话；`openspec/specs/user-admin-management/spec.md` 28–34 行要求禁用、到期或重置后立即撤销并使旧 Cookie 得到 401；`openspec/specs/rbac-authorization/spec.md` 62–68 行要求 RBAC 变更后立即撤销受影响会话。实现位置：`backend/crates/rhenium-user/src/profile/mod.rs:206-219`、`admin/service.rs:424-435`、`rbac/service.rs:90-99,156-158`；提交语义见 `backend/crates/rhenium-infra/src/db.rs:76-127`；会话读取/撤销见 `backend/crates/rhenium-auth/src/session.rs:208-298,355-374`。
- 证据｜静态确认。`replace_password`/管理员用户更新/角色权限或角色集修改的 PostgreSQL 事务先完成提交；之后才调用 `SessionStore::revoke_user_sessions`。若 Redis 在该窗口不可用，撤销返回错误，但已提交的 DB 改动不会回滚；Redis 中原 `LoginToken`/`LoginUser` 项仍在，`get_session` 仍能返回存储的旧 `AuthSession`。认证中间件以该 SessionStore 结果建立身份，不对 DB 中最新密码、禁用状态或角色作同步复核。因此改密、禁用/到期、RBAC 降权后，旧 Cookie 仍可继续通过认证，直到撤销成功或 token TTL 到期。当前测试未覆盖“事务提交成功、撤销失败、旧 token 仍可访问”的故障路径。
- 影响｜Redis 暂时故障或脚本调用失败时，已重置密码/已禁用账户/权限已被移除的主体可继续使用旧会话；对降权尤其可能继续访问原权限保护的管理操作。处理器返回错误并不能撤销已提交 DB 变更，也不能保证会话被拒绝。
- 修正目标｜对被要求立即撤销的安全敏感状态变更，旧会话即使遇到 Redis 撤销失败也必须被认证层拒绝；不能将“DB 已提交、Redis 最终可能恢复”当作立即生效。
- 参考改进方案｜优先在会话/用户身份边界引入持久化的认证版本（例如 `user_account.auth_version`）：签发会话时携带版本，密码重置、禁用/到期与角色/有效权限变化在同一 PostgreSQL 事务内递增受影响用户版本；认证时在授权任何请求前比较当前版本与会话版本，不匹配即拒绝并尽力清理 Redis。角色权限批量变更需在事务中递增所有受影响用户版本。这样 Redis 删除失败不会保留旧权限。实施前应将该跨 DB/API 行为变更纳入 OpenSpec 和迁移审阅；若改用 outbox 只能保证最终撤销，不足以单独满足规格中的“立即”。主要回归风险是每请求 DB 查询负载和角色影响用户集合的并发一致性，可用批量/缓存版本策略优化，但缓存失效不得成为安全正确性的唯一保障。
- 关闭条件｜最小故障注入集成测试：分别对自助改密、管理员禁用/密码重置、用户角色降权或角色权限删除，先建立有效旧会话，再使 SessionStore 撤销调用失败；确认 DB 变更按既定语义提交后，携带旧 Cookie 的受保护请求仍必须在 handler 执行前返回 401/403 且不能完成原权限操作。Redis 恢复后新登录/其他用户会话正常。另验证未改变安全状态的普通档案更新不会无故使全部会话失效。

### B2-独审-02 · P1 · 批量导入未提供 `need_change_password` 时默认强制首次改密，与规格默认值相反
- 依据与位置｜`openspec/specs/user-admin-management/spec.md:24-26` 明确要求批量导入省略 `need_change_password` 时默认 `false`，生成密码仅在 `need_change_password == false` 时写 `password_initialized = true`。实现：`backend/crates/rhenium-user/src/admin/service.rs:229-242`。
- 证据｜静态确认。项目级与逐项设置均未提供时，`.unwrap_or(true)` 得到 `need_change_password = true`，随后 `password_initialized: !need_change_password` 写为 `false`，而批次导入 SQL 在 `admin/service.rs:300-303` 持久化该值。该行为同时作用于服务端生成密码与显式提供密码的未指定场景；交接要求重点关注生成密码时，场景可直接观察为导入成功响应含一次性生成密码，但新账户被标为尚未初始化，首次使用需先走首次改密。
- 影响｜默认导入行为与已发布规格不一致，批量导入后的账户初始化状态及首次登录流程改变；调用方未传字段时无法获得规格约定的默认账户状态。`tests/user_admin.rs` 当前覆盖生成密码长度/随机特征与重复名等，但未覆盖导入服务默认值。
- 修正目标｜遵循逐项优先、项目级其次、规格默认值最后的优先级；未给出任何 `need_change_password` 时默认 `false`，并使 `password_initialized` 与其取反关系保持明确。
- 参考改进方案｜将 `admin/service.rs:229-232` 的最终 fallback 改为 `unwrap_or(false)`，保留 `item.need_change_password.or(request.need_change_password)` 的优先级；增加导入服务测试覆盖 4 种情况：两级都缺省、仅项目级、仅逐项、逐项覆盖项目级。针对默认缺省场景断言持久化 `password_initialized == true`；显式 `true` 断言为 `false`。测试应同时覆盖生成密码和显式密码，以避免只修一条分支。风险是改变现有调用方依赖的缺省强制改密行为；若产品意图确实是默认强制改密，则应先由 Owner 决定并同步修改获审规格，而不能让实现静默偏离契约。
- 关闭条件｜服务/集成测试验证省略字段后使用规格默认值 `need_change_password=false`，新行 `password_initialized=true`；显式逐项值覆盖项目级值，显式 `true` 得到 `password_initialized=false`；生成密码仍只在导入响应中返回一次，不进入审计日志或其他响应字段。

验收覆盖｜
- 禁止硬删除用户｜在本单元 `auth/profile/security/rbac/admin` 路由与 SQL 检索中未发现 `DELETE FROM user_account` 或用户删除 handler；角色关系表的 `DELETE FROM user_role` 属于角色集替换，不是删除用户。满足（静态检查）。
- Token 仅通过 HttpOnly Cookie 下发且 JSON 不返回 Token/hash｜`auth/mod.rs` 登录响应以 `Set-Cookie` 返回 token，`LoginUserDto` 不含 token/hash；当前审计查看的 DTO/序列化测试也断言不泄露私有字段与 token。满足（静态检查及既有测试）。
- 登录/注册/改密/首次改密与超长密码相邻风险｜注册、普通改密、admin 创建/导入/重置均调用 `validate_strong_password_with_policy`，配置验证将最大值限制在 128 字节；登录验证前缺少长度上限已由 `A3-独审-02` 记录，本报告未重复计数。首次改密要求 `password_initialized == false` 并保留当前 session TTL，符合规格。满足/承接既有编号。
- 禁用、过期、重置及 RBAC 变更后即时撤销｜代码有调用，但 DB 先提交、Redis 撤销失败后旧会话继续有效；`B2-独审-01` 未满足。
- RBAC 高权限边界、最后 sysadmin 保护｜静态检查 `can_manage_role_set`/事务锁路径及 `sysadmin_lock_tests`，未确认本单元新的绕过；5 项 PostgreSQL 并发测试均因未设置临时 PG 而 ignored（见验证边界）。
- 批量导入原子性、重复检测、密码日志安全｜SQL 插入、统计/角色绑定、操作日志在同一事务；唯一冲突通过统一错误映射；审计 detail 仅记录数量和用户名，不记录密码。缺省 `need_change_password` 状态违反规格，见 `B2-独审-02`。
- 公开档案字段投影｜公开 DTO 显式白名单投影 `profile`，不包含邮箱、学号、禁用态、到期时间、密码状态或哈希；静态检查与单测覆盖。满足。
- IP 策略 / IP 地址处理｜查看 CIDR 解析、作用域判断、缺失 IP 策略处理与批量更新路径，未确认本单元新增阻塞问题；真实 Redis/PG 环境竞争未实测。

验证记录｜
- 亲自运行：`git status --short --branch`、`git rev-parse HEAD` 与交接所列 SHA-256 复核命令；结果分别为工作区干净、HEAD `d408302...`、快照 `245dac19...`。
- 亲自运行：`CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/tmp/rhenium-b2-audit-target cargo test --manifest-path /home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/Cargo.toml -p rhenium-user --locked`；通过：17 单元测试、`admin_routes` 5、`user_admin` 6、`user_core` 9、`user_group_b` 8，合计 45 passed、5 ignored、0 failed；doc tests 0。测试构建产物在 `/tmp`，未写入仓库。
- Gemini 提供但本轮未重跑：`cargo clippy --all-targets --all-features --locked -- -D warnings` 通过。此为他人证据，不计为亲自验证。
- 未运行：5 项依赖真实 PostgreSQL 的 `sysadmin_lock_tests`（需明确指定的一次性 `DATABASE_URL`）；真实 Redis 撤销故障/并发测试、完整 API/真实 Cookie 请求测试。故 `B2-独审-01` 为基于静态调用链确认的条件缺陷，尚无真实 Redis 故障注入复现。
- 审计全程未改动仓库、OpenSpec 或契约；本报告写在 bot 报告目录。

复审记录｜—（首轮审计，无待关闭历史编号）。跨单元 `A3-独审-02` 不重复计数。

交还 Neon｜请按 `B2-独审-01`、`B2-独审-02` 组织修复/Owner 决定：先解决安全敏感状态变更在撤销失败时仍放行旧会话的根因；核对批量导入默认值是否遵循当前主规格，若产品意图不同则先由 Owner 决策并修订规格。修复后按本报告关闭条件补证，受影响实现重新初审后再提交整块终审。
