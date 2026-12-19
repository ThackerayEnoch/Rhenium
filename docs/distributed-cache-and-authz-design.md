# Rhenium 分布式缓存、全量分布式锁与 15 分钟接口权限缓存设计文档

- **状态日期**：2026-12-19
- **覆盖范围**：归档 OpenSpec 变更 `2026-12-19-harden-distributed-cache-and-authz`（Block 1 权威代号与分布式锁引擎、Block 2 15 分钟接口权限判定缓存、Block 3 全站 17 族共享缓存）。
- **对应基线**：`ce281d6`（含 `31cf41f` Blocks 1-2 与 `ce281d6` Block 3 与归档），54 个文件，+3224 / -306。
- **衔接前置设计文档**：[`docs/monitor-domain-design.md`](monitor-domain-design.md)、[`docs/judger-domain-design.md`](judger-domain-design.md)、[`docs/user-domain-group-b-design.md`](user-domain-group-b-design.md)。
- **运维配套**：[`docs/guides/cache-cutover-runbook.md`](guides/cache-cutover-runbook.md)、[`scripts/cache-cutover-gate.sh`](../scripts/cache-cutover-gate.sh)。

> **事实口径**：本文所有符号、键前缀、TTL、配置项与错误码均取自 `ce281d6` 真实源码（`git show ce281d6:<path>` 可复核）。凡与归档 `design.md` 的表格不一致处，本文以**代码实测值**为准并显式标注差异。

---

## 1. 架构总览与设计原则

### 1.1 一致性边界

> **规范承诺**：任何在 PostgreSQL 写事务 `COMMIT` **之后**开始的请求，都不得观察到提交前的授权判定、过期可见性或已吊销的会话；任何在途敏感写必须在自己事务内重新核验权威状态。

实现方式是三件套：**PG 权威代号 + 会话吊销发件箱 + 加锁重建式共享缓存**。Redis 从此只承载"可重建的派生数据"，不再承担任何权威事实。

### 1.2 多实例无 L1 驻留

- 进程内只有 **singleflight 合并**（`rhenium-infra/src/cache/singleflight.rs`，162 行），合并完成后立即清除，**不做持久 L1 缓存**。因此多实例之间不存在"本地旧副本"这一层，避免了 L1 失效广播这一整类问题。
- 唯一的进程内缓存例外是 `rhenium-monitor` 的概览外层 `moka`（`<= 2s`，且与共享层一起按本地午夜截断），它只承载仪表盘聚合，不参与授权判定。

### 1.3 PostgreSQL 权威代号（`cache_epoch`）

迁移 [`db/migrations/0006_cache_version_epochs.sql`](../db/migrations/0006_cache_version_epochs.sql)：

```sql
CREATE TABLE IF NOT EXISTS cache_epoch (
    scope TEXT NOT NULL, entity_id BIGINT NOT NULL DEFAULT 0, version BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), PRIMARY KEY (scope, entity_id));
CREATE TABLE IF NOT EXISTS session_revocation_outbox (
    id BIGSERIAL PRIMARY KEY, user_id BIGINT NOT NULL, min_session_epoch BIGINT NOT NULL,
    attempts INT NOT NULL DEFAULT 0, next_retry_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW());
```

- **10 个全局单例作用域**（`entity_id = 0, version = 1`）：`rbac_global`、`sysadmin_members`、`config_public`、`notices_global`、`tags_global`、`languages_global`、`problem_create`、`contest_create`、`user_create`、`issue_create`。
- **实体级作用域**：`user_session(uid)`（按用户，绝不全局）、`user_authz(uid)`、`user_profile(uid)`、`notice_item`、`issue_meta`、`problem_display`、`contest_meta`、`contest_rel`、`contest_announcements`、`contest_problem_proj`、`contest_rank`。
- **事务内原子自增**：`bump_cache_epoch(tx, scope, entity_id)` 与 `bump_cache_epochs_batch(tx, scope, &[id])`（`[epoch.rs:5]`、`[epoch.rs:23]`）用 `INSERT ... ON CONFLICT DO UPDATE SET version = cache_epoch.version + 1` 实现，写在业务事务里，回滚即回滚。
- **绝不把缺失 Redis 键当作版本 0**：权威版本只存在于 PG。某实体从未 bump 过时 PG 版本为 `0`；一旦 bump 到 `v >= 1`，即便 Redis 被 `FLUSHDB`，也能从 PG 解析出 `v`，历史代号 `0..v-1` 永远无法复活。
- 载荷重建在 `REPEATABLE READ READ ONLY` 快照事务内进行（`begin_read_snapshot`），代号与事实数据同快照读出，避免"新代号 + 旧数据"。

### 1.4 崩溃安全会话撤销发件箱

吊销不再依赖"提交后尽力删 Redis"：所有吊销写在同一事务里 `INSERT session_revocation_outbox (user_id, min_session_epoch)`，由后台扫描循环（受 `LockCronJob("session_revocation_sweep")` 保护）按 `next_retry_at` 幂等重试，直到成功清除。写者崩溃也不会让旧令牌继续通过认证——见 §3。

### 1.5 17 族全覆盖与运行时原子键边界

`SharedCacheFamily`（`keys.rs:131`）恰好 17 个变体，`SharedCacheFamily::ALL` 与 [`backend/crates/rhenium-infra/tests/cache_registry.rs`](../backend/crates/rhenium-infra/tests/cache_registry.rs) 逐字对齐。该测试同时断言：**运行时原子键必须落在共享注册表之外**——`LoginToken`、`LoginUser`、`UserMinEpoch`、`OnlineTokenIndex`、`LoginFailCount`、`IpLoginSpeed`、`SubmissionCooldown`、`SubmissionMinuteWindow`、`JudgePendingQueue`、`SubmissionStatus`、`ContestEndNotified`、`ImageBytes`、各类锁键与 `CacheInvalidatePubSub` 均不得以 `rhenium:cache:v2:{...}:d` 形态出现。这条断言把"哪些是缓存、哪些是状态机"变成了可机检的边界。

---

## 2. 统一分布式锁防击穿引擎

### 2.1 键布局与信封

- 数据键 `rhenium:cache:v2:{<tag>}:d`，锁键 `rhenium:cache:v2:{<tag>}:l`（登记为 `RedisKey::CacheV2Lock`，`is_lock_key() == true`）。两者共享同一 `{<tag>}` hash tag，**同槽位**，为 Cluster 留出兼容余地（本变更不声称已验证原生 Cluster）。
- `CacheEnvelope<T>`（`locked.rs:19`）：`schema_ver = 1`、`epoch_tuple`（代号签名，如 `e12_3_8`）、`published_at_ms`、`valid_until_ms: Option<i64>`、`entry: Found(T) | NotFound`。`schema_ver` 不识别或载荷损坏 → `warn` 后按 miss 处理，绝不当作有效命中。

### 2.2 合并、租约与原子发布

入口是 `CacheClient::get_or_load_locked`（`locked.rs:139`）与按代号版本化的 `get_or_load_versioned`（`locked_versioned.rs`）。流程：

1. **快路径**：`GET data_key`，区分 `Hit` / `Miss` / `RedisError`。命中需同时满足 `schema_ver == 1`、`epoch_tuple` 精确相等、（如有）`now_ms < valid_until_ms`。
2. **进程内 singleflight**：同进程并发合并为 1 个竞争者，无持久 L1。
3. **Leader**：`SET lock_key <uuid> NX PX <lock_lease_ms>` → 双检 `GET data_key` → 在 `loader_deadline_ms` 内跑 loader，同时每 `lock_renew_interval_ms` 续租；续租返回 `false` 即标记租约丢失并放弃发布。
4. **发布前复核有效期**：`valid_until_ms` 存在时重算 `remaining_ms`，`<= 0` 就**不发布**（释放锁后按新边界重取一次），并把 `min(ttl_ms, remaining_ms)` 作为 `PX`。
5. **单脚本原子发布 + 条件释放**（`locked.rs:16`）：

   ```lua
   if redis.call('GET', KEYS[1]) ~= ARGV[1] then return 0 end;
   redis.call('SET', KEYS[2], ARGV[2], 'PX', tonumber(ARGV[3]));
   redis.call('DEL', KEYS[1]);
   return 1
   ```

   租约校验保证被暂停的旧 Leader 既不能覆盖新值、也不能删掉新 Leader 的锁；跨代号隔离靠 `epoch_tuple` 同时进键与进读校验。
6. **失败语义**：`redis` 返回 `0` → 不写不删锁，重读一次数据键，仍无有效值则 **503 `ServiceUnavailable`**。`NotFound` 以 `negative_ttl_secs`（默认 30s）负缓存（**404 只在"确实不存在"时**使用，`ProblemHidden` 这类 403 不缓存）；其余 `4xx` 原样透传、不缓存（显式 `AuthzDecision::Deny` 除外）；`5xx` 一律不缓存。取消时 `ReleaseOnDrop`（`locked.rs:63`）尽力释放。
7. **Follower**：零 loader 调用，按 `25ms → 50ms → 100ms` 抖动重试，预算 `lock_wait_budget_ms`（默认 3000ms）；锁消失则尝试接管。诚实的崩溃上界：Leader 刚拿到 5000ms 租约就崩溃，3s 内的跟随者会确定性返回 503；5000ms 之后的请求可干净接管。

### 2.3 `[cache]` 配置（`CacheConfig`，`rhenium-infra/src/config.rs:249`）

| 字段 | 默认 | 校验 |
| --- | --- | --- |
| `v2_read_enabled` | `true` | 关闭时业务/授权缓存**直接读 PG**，不读旧固定键；**绝不**跳过认证、登录签发与 `user_session` 校验 |
| `lock_lease_ms` | `5000` | `2000..=60000` |
| `lock_renew_interval_ms` | `1500` | `>= 250` 且 `renew * 2 < lease`（拒绝 1s 租约配 2s 续期这类死组合） |
| `lock_wait_budget_ms` | `3000` | `100..=30000` |
| `loader_deadline_ms` | `8000` | `500..=60000` |
| `negative_ttl_secs` | `30` | `1..=300` |
| `authz_max_ttl_secs` | `900` | `1..=900` |

`JudgerConfig` 拒绝 `[cache]` 段（进程边界隔离）。

---

## 3. 崩溃安全会话代号与登录签发防竞态

### 3.1 零公开 DTO 变化的内部封装

`AuthSession`（OpenAPI/TS 契约）**不变**。`SessionStore` 写入 Redis 的是内部包装 `StoredSession { #[serde(flatten)] session: AuthSession, #[serde(default)] session_epoch: Option<i64> }`（`rhenium-auth/src/session_epoch.rs:6`，`pub(crate)`）。升级前签发的令牌反序列化为 `session_epoch: None`，保证平滑过渡。

### 3.2 受控签发

- 慢速密码校验在**任何 PG/Redis 锁之外**执行。
- 校验通过后开一个短 PG 事务，`SELECT is_disabled, expire_at, password_hash FROM user_account WHERE id = $1 FOR UPDATE` —— 与 `update_user_roles`、`admin::update_user`、`change_password`、`update_role_permissions`（按 `user_id` 升序）锁同一行，从而在 `cache_epoch(user_session, uid)` 行尚不存在时也构成互斥。确认账号仍有效、`password_hash` 未变，读取最新 `(roles, perms, 用户会话代号 E)` 后立即提交。
- **单调代号守卫的 Redis Lua**（`SessionStore::issue_with_epoch`，`session.rs:188`；`issue_session` 委托为 `issue_with_epoch(session, 0)`，`session.rs:170`）：维护 `rhenium:auth:user_min_epoch:{uid}`，脚本内 `floor = max(min_epoch, existing_epoch)`；`incoming_epoch < floor` 时**立即中止**（不删旧令牌、不写反向映射、不写在线索引）；否则原子踢旧、写入带 `session_epoch` 的载荷、更新反向映射与在线索引，并把 floor 推进到 `incoming_epoch`。
- **签发后复核**：Lua 返回 `1` 后立刻读 PG `user_session(uid)`，若 `pg_ver > incoming_epoch`，以 `min_session_epoch = pg_ver` 执行条件清理并让本次登录失败——**绝不**返回 200 配一具死会话，也**绝不**把旧认证载荷重新盖上新时代号。

### 3.3 中间件先核验、后续期

`require_auth_middleware`（`middleware.rs:47`）调用 `SessionStore::get_and_renew_with_context`（`session.rs:327`），其内部顺序是**先** `get_stored_session` 读出 `StoredSession`、**再** `authorize_session` 从 PG 主库核对 `user_session(uid)` 并构造 `AuthzContext`、**最后**才进入 `LUA_RENEW` 滑动续期。命中条件为 `stored.session_epoch == Some(auth_ver)`，或 `None && auth_ver == 0`。不匹配（含 `None` 而 `auth_ver >= 1`）→ **立即 401 `ErrorCode::AuthTokenExpired`**、**不续期 TTL**、并触发针对该令牌的条件清理。也就是说，被判死的会话连一次 TTL 刷新都拿不到。

### 3.4 条件清理与受控切流

- 清理脚本把 `user_min_epoch(uid)` 推进到 `max(current, min_session_epoch)`，并**仅当**载荷内 `session_epoch < min_session_epoch`（或 `None` 且 `min_session_epoch >= 1`）时才删除令牌、反向映射与在线索引。因此用户吊销后重新登录（`session_epoch == min_session_epoch`）不会被延迟重试误删。
- 失败进入 `session_revocation_outbox` 由扫描循环退避重试（`due_session_revocations`、`retry_session_revocation(s)_batch`、`confirm_session_revocations_batch`，`epoch.rs:77-159`）。
- **切流门禁**：唯一受支持的路径是"加列迁移 → 新池以 `v2_read_enabled=false` 预热 0% 入口 → 排空旧池在途登录/写（超时则**中止**）→ 100% 切新池 → 再开 `v2` 读"。常规回滚只需 `v2_read_enabled=false`（保持代号校验与发件箱排空）；降级到 `0006` 之前的二进制另需"排空发件箱至 0 行 + 清理可重建前缀 + 再升级屏障"。操作细节见 [`docs/guides/cache-cutover-runbook.md`](guides/cache-cutover-runbook.md)，自动化门禁见 [`scripts/cache-cutover-gate.sh`](../scripts/cache-cutover-gate.sh)（提供 `CACHE_CUTOVER_OUTBOX_PROBE`、`CACHE_CUTOVER_SET_BYPASS`、`CACHE_CUTOVER_REUPGRADE_PROBE` 等子命令，任何一步探测失败即中止）。

---

## 4. 15 分钟强一致接口权限判定缓存（`AuthzContext`）

### 4.1 入口与策略族

`AuthzContext`（`rhenium-auth/src/authz/context.rs:23`）在中间件与业务服务之间共享，业务层不再自行读 `AuthSession.roles/perms` 判断。四类入口：

| 入口 | 策略 ID | 说明 |
| --- | --- | --- |
| `auth:active` | `AuthzPolicyId` | 登录有效性与账号状态（`AuthoritativeUserRbac::active_at`） |
| `rbac:exact:<P>` | 精确权限码 | 全部 `/api/admin/*` 精确门 |
| `rbac:prefix:<P>` | 前缀权限码 | `problem:update`、`problem:testcase:manage` 等前缀门 |
| `composite` / 资源策略 | `contest_admin_read/write`、`problem_upload` 等 | 组合门与资源级判定（issue / problem / contest / clarification / submission） |

资源级投影（`AuthzProjection`，`authz_read/mod.rs:68`）统一提供 `epoch_tuple()` 与 `boundaries_ms()`，使"代号 + 时间边界"成为缓存的键与有效期来源。

### 4.2 非滑动 900s 上限与未来边界截断

- `valid_until_ms = min(evaluated_at + authz_max_ttl_secs*1000, min_future_boundary_ms)`，其中 `authz_max_ttl_secs.min(900)` 为**硬上限**（`locked_authz.rs:26-33`）。抖动只允许向下减。
- `min_future_boundary_ms` **只采纳严格位于未来的时间戳**（`boundary > evaluated_at_ms`），因此 `running` 阶段的 `contest.start_time` 不会把 TTL 压成 0。
- **双检**：发布前算 `remaining_ms`，命中时再判 `now < envelope.valid_until_ms`（`locked_authz.rs:77`）；跨边界不返回旧判定。`CacheLoadSpec.requires_valid_until`（`locked_versioned.rs:28`）强制授权类条目必须带有效期。
- **快照漂移重试**：loader 在 `REPEATABLE READ` 内比对自己读到的代号与键期望代号，不一致就丢弃本次加载并按新代号重试（`DRIFT_LOAD_ATTEMPT` / `LAST_ATTEMPT`，`locked_versioned.rs:13-14`，上限后 503），避免"旧上下文配新业务行"。
- **权威查询计数诚实披露**：入口路由 1 次窄主键查询，资源路由再加 1 次（共 2 次），单独计入 `authoritative_epoch_queries`；这不是"零 PG"。
- **写事务内复核**：`authz/tx_check.rs` 的 `actor` / `require` 在事务内重新核验权威状态；敏感写不信任预检结果。

---

## 5. 17 族共享缓存注册表

**共享载荷规则**：请求者私有字段（`caller.is_solved`、`caller.solved_count`、`caller.progress`、`caller.is_registered`、`caller.can_manage`、`caller.can_edit_core`、`caller.can_join`，以及未报名者看到的受保护赛事描述/语言）**绝不进入**跨请求共享载荷；目标用户的公开统计（`UserRankPage` 行、`ContestRank` 榜单行、`UserProfile(目标 uid)` 的统计）属于被观察对象的公共投影，可以共享。

| # | 族 | tag 前缀 | 实测 TTL | 代号依赖 | 负缓存 |
| --- | --- | --- | --- | --- | --- |
| 1 | `SystemConfigPublic` | `config_public` | **600s** | `config_public` | 无 |
| 2 | `NoticeList` | `notices_global` | 600s | `notices_global` | 无 |
| 3 | `NoticeInfo` | `notice_info` | **600s** | `notices_global`、`notice_item(id)` | 30s NotFound |
| 4 | `UserProfile` | `user_profile` | 600s | `user_create`、`user_profile(uid)` | 30s NotFound |
| 5 | `UserRankPage` | `user_rank_page` | **15s** | 无 | 无（仅 `page_size=20`） |
| 6 | `AllLanguages` | `languages_global` | **600s** | `languages_global` | 无 |
| 7 | `ContestRank` | `contest_rank` | **15s** | `contest_rank(cid)`、`sysadmin_members` | 无 |
| 8 | `AuthzDecision` | `authz` | `min(900s, 边界)` | 见 §4 | 按策略缓存 Deny |
| 9 | `AllEnabledTags` | `tags_en` | 900s | `tags_global` | 无 |
| 10 | `ProblemStaticDetail` | `prob_st` | 900s | `problem_create`、`problem_display(pid)`、`tags_global`、`languages_global` | 30s NotFound（仅在 DB 确实缺失时） |
| 11 | `ProblemJudgeInfo` | `prob_judge` | 按 `judge_version` | 权威 `problem.judge_version` | 无（版本内不可变） |
| 12 | `ProblemTestcaseInfo` | `prob_tc` | 按 `judge_version` | 权威 `problem.judge_version`（**测试点字节永不入 Redis**） | 无 |
| 13 | `ContestInfoStatic` | `c_info` | 900s | `contest_create`、`contest_meta(cid)`、`languages_global` | 30s NotFound |
| 14 | `ContestAnnouncements` | `c_ann` | 900s | `contest_announcements(cid)` | 无 |
| 15 | `ContestProblemListStatic` | `c_plist` | 900s | `contest_meta(cid)`、`contest_problem_proj(cid)`、`languages_global` | 无 |
| 16 | `ContestProblemDetailStatic` | `c_pdet` | 900s | 同 #15 | 30s NotFound（`seq` 不在该赛） |
| 17 | `MonitorOverviewShared` | `mon_ov` | `min(3s, 至午夜)` | `tz_offset_mins`、`local_day_bucket` | 无 |

> **与归档 `design.md` 的差异（以代码为准）**：设计中 `SystemConfigPublic` 写 15m、`NoticeInfo` 写 15m、`AllLanguages` 写 30m，而实现分别是 **600s / 600s / 600s**（`rhenium-user/src/config/service.rs:94`、`notice/service.rs:138`、`rhenium-problem/src/language/service.rs:15`）；`ContestAnnouncements` 等在代码中统一为 900s。TTL 只影响"无代号事件时最长陈旧时间"，正确性由代号保证，故该差异不改变一致性承诺。

### 5.1 关键约束

- **判题绑定**：`ProblemJudgeInfo` / `ProblemTestcaseInfo` 的键含 `jv<version>`，版本只取权威 `problem.judge_version`（在提交事务内读），**绝不**取 15 分钟授权缓存里的值；判题机按 `(problem_id, judge_version)` 读本地磁盘测试点。
- **监控双层**：共享层 `3s`（`monitor/src/overview/service.rs:197`）叠加本地 `moka` `2s`（`local_expires_at = now + 2000` 截断到午夜，`service.rs:151`），合计 `<= 5s` 且**两层都按本地午夜截断**，跨午夜不泄漏昨日聚合；节点级 judger 探测在合并共享概要**之外**单独执行，保持每节点独立。
- **安全旁路**：`v2_read_enabled = false` 时全部 17 族直接走权威 PG 读，不读任何旧固定键，也不会读到"上一次部署遗留的暖值"。

---

## 6. 验证体系与观测指标

### 6.1 结构化指标（`CacheMetricsSnapshot`，`cache/metrics.rs:19`）

`hits`、`misses`、`business_loader_calls`、`entry_authz_loader_calls`、`resource_authz_loader_calls`、`authoritative_epoch_queries`、`lock_waits`、`lock_timeouts`、`renew_failures`、`stale_publish_rejections`、`redis_errors`。前三类 loader 计数与权威查询计数分开，使"缓存省了多少次业务重建"与"为一致性付出了多少次窄查询"可分别度量。Redis 失败只记录固定原因与标签，不回显命令细节。

### 6.2 多进程验收

验证资产分布在三个 Block 共 26 个测试文件（`backend/apps/rhenium-api/tests/cache_block{1,2,3}/**`）：

| Block | 覆盖要点 |
| --- | --- |
| Block 1 | 同键 200 并发跨 2 进程合并（`business_loader_calls == 1`）、陈旧租约发布演练（`stale_publish_rejections >= 1`）、登录签发竞态三例（含"晚到登录不得返回 200 配死会话"）、切流/回滚/`FLUSHDB` 不复活 |
| Block 2 | 与**原始未缓存基线**逐条对拍 `200/400/401/403/404` 与 `ErrorCode`、899s vs 900s 边界、跨进程吊销、同键与异键并发分离计数 |
| Block 3 | 17 族全覆盖、跨实体失效（改题目标题同时失效详情/赛内题单/赛内题面/榜单）、负缓存后新建立即可见、`v2_read` 开关与安全旁路 |

`rhenium-infra/tests/cache_registry.rs` 另锁定"17 个 tag 前缀顺序"与"运行时原子键必须落在 v2 注册表之外"两条静态不变量。

### 6.3 已知边界

1. **单端点 Redis**：已验证范围是共享单端点 Standalone / 托管 Sentinel 代理解析；原生 Cluster 与 `SessionStore` 多键同槽对齐**未验证**，本文不做兼容性承诺（键布局只是"Cluster-ready"）。
2. **授权路径不是零 PG**：入口 1 次、资源路由 2 次窄主键查询是刻意换取强一致的成本，已单独计量。
3. **Leader 崩溃的确定性 503**：租约 5s 内的跟随者会拿到 503 而非降级读库（Opt-1A 为默认选择；Opt-1B 降级读库未启用）。
4. **本地未复跑 E2E**：Block 1-3 的多进程验收需真实 PG + Redis + ≥2 进程，本文按其测试资产与归档记录陈述覆盖面，未在本机重跑。
5. **`B5-独审-03` 未在本变更闭合**：`ContestProblemDto`（列表）仍不暴露每题 `languages`，`ContestProblemListStatic` 只缓存现有字段并保留内部语言交集能力；若后续扩展该 DTO，需单独变更。
