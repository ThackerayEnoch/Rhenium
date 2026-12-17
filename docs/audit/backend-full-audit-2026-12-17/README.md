# Rhenium 后端全量独立审计总报告（2026-12-17）

- **审计目标**：对 Rhenium 后端**底层公共部分**（`rhenium-core`、`rhenium-infra`、`rhenium-auth`、DB 迁移/种子与配置/脚本）及 **`rhenium-api` 装配层与 5 大业务域**（`rhenium-api`、`rhenium-user`、`rhenium-problem`、`rhenium-contest`、`rhenium-submission`、`rhenium-monitor`）执行逐单元全量只读独立审计。
- **固定基线**：`master @ d408302feb429ae2f17a086308963c83c4556fef`（全程干净工作区，只读审计，零代码/OpenSpec/契约改动）。
- **覆盖范围**：除 Step 8.6 已独立终审通过的 `rhenium-judger` 外，完整覆盖其余 **9 个 Rust crate（178 个 Rust 文件 / 35,049 行）+ 4 份 SQL 迁移 + 1 份初始化种子 + 3 份配置模板 + 迁移引导脚本 + OpenAPI/TS 契约**，并显式核查与 `rhenium-judger` 的跨界接缝。
- **组织与审计角色**：总控与台账汇总 `Gemini (Neon)`；独立审计员 `GPT6.3`（全部 10 份原始报告与 3 份实测复验证据原文保留在本目录 `A1/`～`B7/` 下）。

---

## 一、执行摘要（Executive Summary）

### 1.1 总体统计（已去重）

| 严重级别 | 数量 | 说明 |
| --- | ---: | --- |
| **P0（严重数据损坏 / 核心流程整体不可用）** | **0** | 本基线未发现 P0 阻塞缺陷 |
| **P1（错误业务结果 / 关键验收失败 / 违反强制契约）** | **22** | 分布于 8 个单元，多项已通过独立 PostgreSQL 18.3、`rustc` 或回环服务实测复现 |
| **P2（非阻塞局部问题 / 硬化与容量债）** | **16** | `A2-独审-04` 归并至 `A1-独审-02`（不重复计数）；`A2-独审-03` 已撤回（不计入） |
| **既有全局架构延期项（Step 8.6 延续）** | **单列** | `ARCH-独审-01`、`ARCH-独审-03`（确认仍存在，不重复计入上述 22 P1 / 16 P2） |

### 1.2 已确认健康的核心红线与底线

- **业务红线全绿**：全仓静态核对确认无用户、题目、比赛硬删除路由或 SQL；认证采用纯 `HttpOnly` Cookie 签发，登录 DTO 不返 Token 或密码哈希；公开档案严格白名单投影。
- **核心数据库与迁移健康**：隔离 PostgreSQL 18.3 顺序执行 `0001`～`0004` 迁移及连续两次执行 `001_init_rbac_languages.sql` 均通过；确认外键数为 `0`、38/38 RBAC 权限与 7/7 语言配置精确对齐。
- **OpenAPI 契约整体对齐**：`gen_openapi` 产出与 `contracts/openapi.json` 字节一致，89 路径 / 110 操作零重复 `operationId`，零 `InternalJudgeTask`/`InternalJudgeResult` 外泄。
- **核心判题回写与重判原子性健康**：隔离 PostgreSQL 18.3 实测验证并发重复终态仅计一次、乱序 AC 首解校正、过期 `judge_version` 忽略、明细写失败事务回滚重投、重判与回写并发不踩踏、5,001 条上限拒绝、毒丸分流均通过所测场景。

---

## 二、10 单元审计结果与原文归档索引

| 进度 | 单元 | 审计范围与体量 | 快照 SHA-256（前 8 位） | 终审结论 | P0 | P1 | 新增 P2 | 独立报告与实测证据（本目录原件） |
| --- | --- | --- | --- | --- | ---: | ---: | ---: | --- |
| 1/10 | **A1** | `rhenium-core`（7 文件 / 1,568 行）+ `db/migrations` + `db/seed` | `e51dbf93` | **`FINAL_APPROVED`** | 0 | 0 | 2 | [A1-rhenium-core-and-db-audit.md](A1/A1-rhenium-core-and-db-audit.md) |
| 2/10 | **A2** | `rhenium-infra`（16 文件 / 5,311 行）+ `config/` + `scripts/lib` + 迁移冒烟 | `1eb4595f` | `FINAL_CHANGES_REQUESTED` | 0 | 4 | 4 | [A2-rhenium-infra-audit.md](A2/A2-rhenium-infra-audit.md) |
| 3/10 | **A3** | `rhenium-auth`（10 文件 / 2,623 行） | `d7d7e382` | `FINAL_CHANGES_REQUESTED` | 0 | 2 | 2 | [A3-rhenium-auth-audit.md](A3/A3-rhenium-auth-audit.md) |
| 4/10 | **B1** | `rhenium-api`（10 文件 / 5,643 行）+ `contracts/` | `0dc876d8` | `FINAL_CHANGES_REQUESTED` | 0 | 1 | 2 | [B1-rhenium-api-audit.md](B1/B1-rhenium-api-audit.md) |
| 5/10 | **B2** | `rhenium-user` 子块 A（25 文件 / 4,659 行：认证/档案/安全/RBAC/管理） | `245dac19` | `FINAL_CHANGES_REQUESTED` | 0 | 2 | 0 | [B2-rhenium-user-part-a-audit.md](B2/B2-rhenium-user-part-a-audit.md) |
| 6/10 | **B3** | `rhenium-user` 子块 B（13 文件 / 2,446 行：配置/公告/工单/上传） | `e4afc4aa` | `FINAL_CHANGES_REQUESTED` | 0 | 3 | 0 | [B3-rhenium-user-part-b-audit.md](B3/B3-rhenium-user-part-b-audit.md) |
| 7/10 | **B4** | `rhenium-problem`（23 文件 / 3,316 行） | `ecfae762` | **`FINAL_APPROVED`** | 0 | 0 | 1 | [B4-rhenium-problem-audit.md](B4/B4-rhenium-problem-audit.md) |
| 8/10 | **B5** | `rhenium-contest`（29 文件 / 4,052 行） | `1429a0e4` | `FINAL_CHANGES_REQUESTED` | 0 | 3 | 1 | [B5-rhenium-contest-audit.md](B5/B5-rhenium-contest-audit.md) · [SQL-repro.md](B5/SQL-repro.md) |
| 9/10 | **B6** | `rhenium-submission`（19 文件 / 2,308 行） | `cba6fad4` | `FINAL_CHANGES_REQUESTED` | 0 | 3 | 2 | [B6-rhenium-submission-audit.md](B6/B6-rhenium-submission-audit.md) · [Evidence.md](B6/Evidence.md) |
| 10/10 | **B7** | `rhenium-monitor`（21 文件 / 2,157 行） | `700548a1` | `FINAL_CHANGES_REQUESTED` | 0 | 4 | 2 | [B7-rhenium-monitor-audit.md](B7/B7-rhenium-monitor-audit.md) · [Evidence.md](B7/Evidence.md) |
| **合计** | **10 单元** | **9 Crate / 178 Rust 文件 / 35,049 行 + SQL/配置/契约** | — | **2 通过 / 8 待整改** | **0** | **22** | **16** | **10 份独立报告 + 3 份实测证据** |

---

## 三、跨单元共性根因图谱

将 22 项 P1 与 16 项 P2 横向聚类后，问题高度集中在 **6 类系统性模式**，非常适合按同根因成批闭环，避免逐文件打补丁：

1. **安全边界与输入/响应限额缺口（6 P1 + 7 P2）**：
   - 凭据脱敏未覆盖所有子配置（`A2-独审-01`）、存储根软链未拒（`A2-独审-02`）、登录验证前无密码字节上限（`A3-独审-02`）、编译代理读取上游无界响应体（`B1-独审-01`）、已知配置接受 JSON 位置数组（`B3-独审-02`）、存储扫描 I/O 失败仍报健康且无超时（`B7-独审-04`）。
2. **公开契约与跨层字段不变量漂移（3 P1 + 2 P2）**：
   - `AuthSession` 内部对象误入 OpenAPI/TS（`A3-独审-01`）、GET 图片响应在 OpenAPI 标成 `text/plain`（`B3-独审-03`）、`node_id` 64 字符 vs 128 字节校验分叉导致消费端误拒合法终态（`A2-独审-05`）。
3. **多查询读快照撕裂与跨日缓存键（4 P1）**：
   - 比赛榜单分题/总计（`B5-独审-01`）、监控总览摘要/分组（`B7-独审-01`）、异常日志分页/未解决总数（`B7-独审-02`）均因未共用短只读 `REPEATABLE READ` 事务而在并发写入下出现自相矛盾的响应；总览缓存键缺时区/本地日窗口起点致跨零点脏读（`B7-独审-03`）。
4. **DB 事务提交后外部副作用（Redis/MQ）可靠性缺口（5 P1 + 2 P2）**：
   - 提交/重判事务提交后 MQ 发布若中断遗留永久 `Pending`（`B6-独审-01`）、终态清队列失败仍 ACK 且重投跳过清理（`B6-独审-02`）、索引 `Ok(false)` 跳过发布仍报成功（`B6-独审-03`）；DB 提交后 Redis 会话撤销或缓存 DEL 失败时，旧 Cookie（`B2-独审-01`）或已撤回公开配置/公告（`B3-独审-01`）在 TTL 内仍继续生效。
5. **产品与主规格口径冲突（3 P1，需 Owner 拍板）**：
   - 批量导入缺省 `need_change_password`（`B2-独审-02`）、比赛协作者权限边界（`B5-独审-02`）、赛题列表语言交集字段（`B5-独审-03`）。
6. **数据库迁移引导器与容量债务（1 P1 + 5 P2）**：
   - `db-migrate.{sh,ps1}` 仅查 8 张表导致残缺旧库被误认领为完整 `0001`（`A2-独审-06`）及既有 `0001+0002` 接管/冒烟脚本过期（`A1-独审-02`、`A2-独审-07`）；测试点全内存 ZIP 导出（`B4-独审-01`）、冷榜全量加载排序（`B5-独审-04`）、重判全载源码（`B6-独审-05`）。

---

## 四、全部 22 项 P1 阻塞缺陷总台账（按建议整改批次归类）

### Batch R1：安全边界、输入校验与公开契约收口（9 P1，零 DB 迁移）

| 编号 | 单元 | 精确位置 | 缺陷与实证摘要 | 原报告 |
| --- | --- | --- | --- | --- |
| `A2-独审-01` | A2 | `rhenium-infra/src/config.rs:210-217,271-286,302-314`、`mq.rs:43-47`、`db.rs:129-137` | `PgConfig`/`MqConfig`/`GoJudgeConfig` 的 `Debug` 未统一脱敏，`JudgerConfig` 嵌套地址暴露合成凭据标记（**已复现**） | [A2](A2/A2-rhenium-infra-audit.md) |
| `A2-独审-02` | A2 | `rhenium-infra/src/storage.rs:88-95,165-179,277-282,302-333,366-395` | `StoragePaths` 未拒绝存储基目录本身为符号链接（**已复现**） | [A2](A2/A2-rhenium-infra-audit.md) |
| `A2-独审-05` | A2 跨 B6 | `rhenium-infra/src/config.rs:900-905`、`cache/client.rs:33-49`、`submission/consumer/handler.rs:40-49,65-72` | 43–64 汉字 `node_id` 获配置/Judger/DB `VARCHAR(64)` 接受，却被缓存 128 字节限额拒收，致消费端 `Ok(false)` 丢弃合法终态（**已复现**） | [A2](A2/A2-rhenium-infra-audit.md) |
| `A3-独审-01` | A3 跨 B1 | `rhenium-auth/src/lib.rs:29-40`、`rhenium-api/src/openapi.rs:190` | 内部服务端对象 `AuthSession` 导出至 `contracts/openapi.json` 与 `contracts/ts/AuthSession.ts`（静态确认） | [A3](A3/A3-rhenium-auth-audit.md) |
| `A3-独审-02` | A3 跨 B2 | `rhenium-user/src/auth/mod.rs:157-171`、`rhenium-auth/src/password.rs:80-109` | 登录入口与 `verify_password` 未在 `spawn_blocking` 前限制超长密码字节数，可借 2 MiB body 反复消耗密码校验 CPU/线程池（调用链确认） | [A3](A3/A3-rhenium-auth-audit.md) |
| `B1-独审-01` | B1 | `rhenium-api/src/checker_compile.rs:38-52,81-115` | 编译代理对上游 HTTP 200 直接调用无界 `response.json()`，无 `Content-Length` 或流式字节上限（静态确认） | [B1](B1/B1-rhenium-api-audit.md) |
| `B3-独审-02` | B3 | `rhenium-user/src/config/service.rs:13-15,39-81,121-127`、`config/dto.rs:35-65` | `site.basic`、`auth.policy`、`home.banners` 接受 JSON 位置数组并原样落库，违反对象约束（**`rustc` 链接实测复现**） | [B3](B3/B3-rhenium-user-part-b-audit.md) |
| `B3-独审-03` | B3 | `rhenium-user/src/upload/mod.rs:54-73`、`contracts/openapi.json:4808-4818` | `GET` 图片端点 OpenAPI 200 声明为 `text/plain` 字符串，与实际返回四种图片原字节不符（**实测比对确认**） | [B3](B3/B3-rhenium-user-part-b-audit.md) |
| `B7-独审-04` | B7 跨 A2 | `rhenium-monitor/src/system/service.rs:47-55,75-85`、`system/dto.rs:122-132`、`infra/storage.rs:191-234` | 目录读失败仍报 `healthy=true, truncated=true`，且存储扫描缺少独立超时预算与阻塞任务约束（**隔离目录实测复现**） | [B7](B7/B7-rhenium-monitor-audit.md) |

### Batch R2：读快照一致性与监控跨日缓存键（4 P1，零 DB 迁移）

| 编号 | 单元 | 精确位置 | 缺陷与实证摘要 | 原报告 |
| --- | --- | --- | --- | --- |
| `B5-独审-01` | B5 | `rhenium-contest/src/rank/service.rs:94-125` | 赛题统计与全场总计两次查询未共用 `REPEATABLE READ` 读快照，并发回写时返回分题 0 AC / 全场 1 AC（**PG 18.3 实测复现**） | [B5](B5/B5-rhenium-contest-audit.md) · [SQL](B5/SQL-repro.md) |
| `B7-独审-01` | B7 | `rhenium-monitor/src/overview/service.rs:78-101,115-122`、`overview/queries.rs:19-99` | 总览摘要与判决/语言分组未共用短只读 `REPEATABLE READ` 事务，并发回写时返回摘要 0 AC / 分组 1 AC（**PG 18.3 实测复现**） | [B7](B7/B7-rhenium-monitor-audit.md) · [Ev](B7/Evidence.md) |
| `B7-独审-02` | B7 | `rhenium-monitor/src/errors/service.rs:90-136` | 异常列表与 `unresolved_count` 未共用读快照，并发解决时返回 1 条未解决记录但 `unresolved_count=0`（**PG 18.3 实测复现**） | [B7](B7/B7-rhenium-monitor-audit.md) · [Ev](B7/Evidence.md) |
| `B7-独审-03` | B7 | `rhenium-monitor/src/lib.rs:22-24,44-47`、`overview/service.rs:56-67` | 总览缓存键缺时区偏移与本地日窗口起点，UTC+8 跨零点后仍返回前日统计 `7→7`（**窗口+缓存实测复现**） | [B7](B7/B7-rhenium-monitor-audit.md) · [Ev](B7/Evidence.md) |

### Batch R3：产品/规格口径确认项 + 迁移引导器加固（4 P1，含 3 项待 Owner 拍板）

| 编号 | 单元 | 精确位置 | 缺陷与实证摘要 | 原报告 |
| --- | --- | --- | --- | --- |
| `A2-独审-06` | A2 | `scripts/lib/db-migrate.sh:24-42,72-79`、`scripts/lib/db-migrate.ps1:17-26,32-37` | 仅凭 8 张表认领无账本旧库，缺 `language` 等表的残缺旧库被误认领并记满 `{1,2,3,4}`（**PG 18.3 实测复现**） | [A2](A2/A2-rhenium-infra-audit.md) |
| `B2-独审-02` | B2 | `rhenium-user/src/admin/service.rs:229-242` | **[待拍板]** 批量导入缺省 `need_change_password` 实现为 `unwrap_or(true)`，与主规格 `user-admin-management:24-26` 默认 `false` 相反 | [B2](B2/B2-rhenium-user-part-a-audit.md) |
| `B5-独审-02` | B5 | `rhenium-contest/src/contest/{service,participants,validation,mod}.rs`、`announcement/mod.rs`、`clarification/mod.rs`、`rank/mod.rs` | **[待拍板]** 比赛协作者可邀默认用户并显示 `can_manage=true`，但被全局权限拦截无法管公告/名单/统计（主规格承诺与 D2 冲突） | [B5](B5/B5-rhenium-contest-audit.md) |
| `B5-独审-03` | B5 | `rhenium-contest/src/problem/{service,dto}.rs`、`contracts/openapi.json:10850,10923` | **[待拍板]** 主规格 `contest-problems-and-collab:17` 要求赛题列表与详情均返回语言交集，实际仅详情返回（**PG 18.3 实测复现**） | [B5](B5/B5-rhenium-contest-audit.md) · [SQL](B5/SQL-repro.md) |

### Batch R4：判题派发 Outbox 与队列排位一致性（3 P1，含新 DB 迁移）

| 编号 | 单元 | 精确位置 | 缺陷与实证摘要 | 原报告 |
| --- | --- | --- | --- | --- |
| `B6-独审-01` | B6 | `rhenium-submission/src/rejudge/service.rs:76-105`、`submit/service.rs:147-149,172-199`、`rhenium-api/src/http.rs:173-194` | 事务提交 `Pending` 后在 MQ 发布阶段遇取消/超时/重启，后续条目永久滞留 `Pending` 未派发（**PG 18.3 实测复现**） | [B6](B6/B6-rhenium-submission-audit.md) · [Ev](B6/Evidence.md) |
| `B6-独审-02` | B6 | `rhenium-submission/src/consumer/handler.rs:65-68,91-111,159-181`、`consumer/mod.rs:103-114`、`query/detail.rs:169-174` | 终态清 Redis 待判队列报错仍 ACK，重投后跳过清理致旧成员长期残留、后续排位失真（**替身实测复现**） | [B6](B6/B6-rhenium-submission-audit.md) · [Ev](B6/Evidence.md) |
| `B6-独审-03` | B6 | `rhenium-submission/src/submit/service.rs:203-215`、`rejudge/service.rs:89-105` | 索引返回 `Ok(false)` 跳过发布却仍报告成功计数，掩盖实际未确认派发（**替身实测复现**） | [B6](B6/B6-rhenium-submission-audit.md) · [Ev](B6/Evidence.md) |

### Batch R5：会话撤销与公开缓存版本强一致（2 P1，含新 DB 迁移）

| 编号 | 单元 | 精确位置 | 缺陷与实证摘要 | 原报告 |
| --- | --- | --- | --- | --- |
| `B2-独审-01` | B2 跨 A3 | `rhenium-user/src/profile/mod.rs:206-219`、`admin/service.rs:424-435`、`rbac/service.rs:90-99,156-158` | DB 事务提交后再撤 Redis session，Redis 故障时旧 Cookie 在 TTL 内继续通过认证（静态调用链确认；建议事务内 `auth_version` 递增 + 认证比对） | [B2](B2/B2-rhenium-user-part-a-audit.md) |
| `B3-独审-01` | B3 跨 A2 | `rhenium-user/src/config/service.rs:85-145`、`notice/service.rs:80-328`、`infra/cache/client.rs:459-470` | DB 事务提交后 `invalidate_many` 吞掉 Redis DEL 错，公开 GET 在 ~10m TTL 内继续返回已转私有配置或已隐藏/删除公告（静态调用链确认；建议事务内 `public_revision` 或取消易撤回项缓存） | [B3](B3/B3-rhenium-user-part-b-audit.md) |

---

## 五、全部 16 项 P2 非阻塞缺陷与既有全局延期项

| 编号 | 单元 | 精确位置 | 摘要 | 建议归属 |
| --- | --- | --- | --- | --- |
| `A1-独审-01` | A1 | `rhenium-core/src/types.rs:106` | `pub struct $name(pub NonZeroI64)` 允许外部 crate 绕过校验构造负 ID | Batch R1 |
| `A1-独审-02` | A1/A2 | `scripts/tests/migration-bootstrap.sh:34-36,48-50,62-70` | 迁移冒烟测试仍断言只有 `0001/0002` 且 `0003_failure.sql` 撞号（含 `A2-独审-04`） | Batch R3 |
| `A2-独审-07` | A2 | `scripts/lib/db-migrate.{sh,ps1}` | 已有 `0001+0002` 的无账本旧库接管失败，PowerShell 冒号切分不一致 | Batch R3 |
| `A2-独审-08` | A2 | `rhenium-infra/src/{config,db,mq}.rs` | 服务 URL/DSN 仅做协议前缀检查，未校验有效 host/port | Batch R1 |
| `A2-独审-09` | A2 | `rhenium-infra/src/config.rs:867-871,916-921` | 并发配置允许超过 `Semaphore::MAX_PERMITS` | Batch R1 |
| `A2-独审-10` | A2 | `rhenium-infra/src/cache/client.rs:76-94,321-350` | 状态缓存 Lua 对未知状态赋终态秩 4 而 Rust 读端判 miss，阻塞同版本终态修复 | Batch R4 |
| `A3-独审-03` | A3 | `rhenium-auth/src/middleware.rs:98-123` | 同名重复 Cookie 隐式取首值，未显式规定拒绝或单值策略 | Batch R1 |
| `A3-独审-04` | A3/A2 | `rhenium-infra/src/cache/client.rs:473-520` | `renew_token_if_needed`、`update_token_user_keep_ttl` 确认无生产调用，建议删除 | Batch R1 |
| `B1-独审-02` | B1 | `rhenium-api/src/http.rs:214-236`、`config.rs:8-40` | `trust_proxy_headers` 为全局布尔开关而非可信代理 CIDR/peer 边界 | Batch R1 |
| `B1-独审-03` | B1 | `rhenium-api/src/checker_compile.rs`、`router_tests.rs` | 缺少编译代理响应体上限/截断永久测试（随 `B1-独审-01` 闭合） | Batch R1 |
| `B4-独审-01` | B4 | `rhenium-problem/src/testcase/{read_handlers,service}.rs` | 测试点 ZIP 导出全量缓存在内存 `Vec`，多次 append 累积可引发并发内存压力 | 独立容量项 |
| `B5-独审-04` | B5 | `rhenium-contest/src/rank/{service,scoreboard}.rs` | 冷榜全量加载提交到内存排序（归档设计 §5.3 已知容量债） | 独立容量项 |
| `B6-独审-04` | B6 | `rhenium-submission/src/consumer/{mod,handler}.rs` | 乱序 `Judging` 进度（8→2→2）覆盖 `judge_node` 并刷新 PG `updated_at`，延后 B7 卡题发现 | Batch R4 |
| `B6-独审-05` | B6 | `rhenium-submission/src/rejudge/{service,service/scope}.rs`、`submit/task.rs` | 重判在判 5,000 上限前已全载源码，且同题重复加载 SPJ | Batch R4 |
| `B7-独审-05` | B7 | `rhenium-monitor/src/system/service.rs:275-302` | Judger `/metrics/system` 返回 200 空体或非 JSON 时仍报 `reachable=true` 且无错误提示 | Batch R1 |
| `B7-独审-06` | B7 | `rhenium-monitor/src/{errors,operation_logs}/` | 过滤参数未先拒绝嵌入 NUL，经 PG 报错映射为 HTTP 500 而非 400（**PG 18.3 实测复现**） | Batch R1 |

**已撤回/归并条目（不计入以上数字）**：
- `A2-独审-03`（撤回）：`deploy/nginx/prod.conf:35-37,46-48` 与 `http.rs:219-236` 共同表明生产 Nginx 设置 `X-Real-IP` 且 API 优先采用。
- `A2-独审-04`（归并）：承接 `A1-独审-02`，不重复计数。

**Step 8.6 既有全局架构延期项（保持单独立项）**：
- `ARCH-独审-01`（测试点同名原位覆盖 vs 在途判题读取不可变快照）、`ARCH-独审-03`（API 单文件上传上限与 Judger 64 MiB 读取上限对齐）、`ARCH-独审-02`、`RUST-独审-01/02`、`6.2`、`6.4`、`8.6-独审-09`。

---

## 六、待 Owner 拍板的 3 项产品/规格口径决策

在启动 **Batch R3** 前，需要 Owner 明确以下 3 项产品意图：

1. **`B2-独审-02`（批量导入默认 `need_change_password`）**：
   - 选项 A：遵循主规格 `user-admin-management:24-26` 改为默认 `false`（生成密码立即可用、`password_initialized=true`）；
   - 选项 B：修订主规格改为默认 `true`（批量导入账号首次登录强制改密）。
2. **`B5-独审-02`（比赛协作者权限边界）**：
   - 选项 A：收口为**场次级资格**，被邀请的协作者无需全局角色即可管理该场公告、名单与统计（不自动授予全局角色，严格跨场隔离）；
   - 选项 B：保留 D2 **全局角色前提**，同步修订主规格，并在邀请协作者接口直接拒绝不具备对应全局权限的默认用户。
3. **`B5-独审-03`（比赛题目列表语言交集）**：
   - 选项 A：按主规格 `contest-problems-and-collab:17` 在赛题列表批量投影可用语言交集并同步 OpenAPI（无 N+1）；
   - 选项 B：修订主规格明确列表保持轻量，仅详情接口返回语言交集。

---

## 七、验证覆盖与未覆盖边界声明

- **已亲自运行的验证**：
  - 全 9 个 crate 的离线锁定 `cargo clippy --all-targets --all-features --locked -- -D warnings` 与离线 `cargo test --locked`（合计 240+ 用例全部通过，含 5 项 `sysadmin_lock_tests` 和 1 项 `live_e2e` 按条件 ignored）；
  - 隔离本地 PostgreSQL 18.3（私有 Unix socket）实测：`0001`～`0004` 迁移与双次幂等种子、`db-migrate.sh` 认领与 0005 回滚、B5 赛题统计撕裂与跨赛限额、B6 并发终态/重判/CAS/失败回滚/取消滞留、B7 总览与异常列表读快照撕裂/并发批量解决/NUL 报错；
  - 本地回环模拟与 `rustc` rlib 实测：B1 编译代理、B3 配置位置数组接收、B7 Judger 64 KiB 指标响应边界与跨零点缓存键。
- **明确未运行项（后续整改验收与上线前需补齐）**：
  - 真实 Redis（Lua 原子脚本、`KEEPTTL`、DEL 故障注入）、真实 RabbitMQ（DLQ/断连重投）、全栈 HTTP `live_e2e` 与真实浏览器/Nginx 跨站 Cookie 实测；
  - `rhenium-user` 5 项在线 PostgreSQL `sysadmin_lock_tests` 与 Docker 版 `scripts/tests/migration-bootstrap.sh`、PowerShell 迁移脚本实测；
  - 多节点并发压力测试与生产目标环境隔离验收（延续 `6.4`）。

---

## 八、建议整改路线图（待 Owner 批准后逐批立项）

按“零 DB 迁移先止血 → 拍板规格冲突 → 含迁移架构加固 → 容量演进”的顺序推进，每批均走完整 **OpenSpec 提案 → GPT6.3 方案审阅 → Owner 批准 → GPT 实施 → 双轴初审 → GPT6.3 整块终审 → Owner 批准归档提交**：

1. **Batch R1（9 P1 + 9 P2，零迁移）**：安全边界、输入/响应限额、公开契约收口与低成本 P2 清理；
2. **Batch R2（4 P1，零迁移）**：统一 `REPEATABLE READ` 读快照（B5/B7）+ 监控总览跨日缓存键修复；
3. **Batch R3（4 P1 + 2 P2，先拍 3 项产品口径）**：迁移引导器完整基线指纹 + `B2-02`/`B5-02`/`B5-03` 定稿收口；
4. **Batch R4（3 P1 + 3 P2，含 DB 迁移）**：判题待派发 Outbox + 队列清理重试 + 精确派发确认语义；
5. **Batch R5（2 P1，含 DB 迁移）**：`auth_version` 会话强撤销 + `public_revision` 公开缓存强一致；
6. **独立容量/架构演进项**：`B4-独审-01`、`B5-独审-04`、`ARCH-独审-01`/`03`。
