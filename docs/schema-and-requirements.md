# Rhenium 数据库结构与功能需求变更规范

> **状态**：已定稿执行基线  
> **对应迁移脚本**：[0001_init.sql](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/db/migrations/0001_init.sql)（**34 张表**、**263 列**、**100% 元数据注释**、**0 外键**）  
> **对应种子脚本**：[001_init_rbac_languages.sql](file:///home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/db/seed/001_init_rbac_languages.sql)

本文档记录 Rhenium 相对原版（Distributed-OnlineJudge / UJNOJ）在数据库重构后**新增、变更及裁剪的所有功能需求与一致性格局**，作为后端编码与新版前端开发的行为契约。

---

## 一、裁剪与移除的功能模块（不进入一期开发）

1. **班级 / 用户组（`group`）**：移除 `group`、`group_user`、`contest_group` 及所有表的 `gid`/`is_group`；竞赛仅通过 `access_mode`（`public`/`protected`/`private`）和 `contest_user` 管理参赛权限。
2. **站内私信与邮件通知（`mail`）**：移除 `mail_message`；赛末提醒与系统私信暂不下线即直接取消，站点公告走 `notice`，赛内通知走 `contest_notification`。
3. **远程判题（Virtual Judge）**：一期专注本地 `go-judge` 沙箱，移除 `remote_judge_account`、爬虫题目导入及 `vjudge_*` 字段。
4. **OI / IOI 赛制得分**：移除所有 `scoring_mode`、`total_score`、`score`、`best_score` 与 `judge_case_mode`（Subtask），一期纯聚焦 ACM/ICPC 赛制。
5. **封榜与查重**：移除 `seal_rank`、`seal_rank_time`、`auto_real_rank` 与 `duplicate_check`，竞赛全程实时出榜。
6. **冗余题目/提交/监控结构**：
   - `problem` 移除 `difficulty`、`case_version`、`is_upload_case`、`is_file_io`、`io_*_file_name`、`user_extra_file`、`judge_extra_file`、`source`；
   - `contest` 移除静态僵尸列 `status` 与 `contest_type`；
   - `contest_problem` 移除 `display_label`（改由前端按 `display_seq` 从 `A` 起算法映射）；
   - `submission` 移除 `share`（代码查看权限改由 `problem.code_share`、`contest.code_share` 与本人/管理员权限决定）；
   - 移除 `contest_record` 与 `contest_solved_problem`（统一由 `submission` 事实表聚合 + Redis 缓存，消除双写错账）；
   - 移除 `log_db_metrics`、`judge_server`、`user_record` 与 `permission` 的 `MENU` 菜单树字段。

---

## 二、因表变更产生的新增与改造功能需求

### 2.1 用户注册、个人资料扩展与精简 RBAC（`user_account`、`role`、`permission`）
- **开放注册与可选学号**：
  - 支持用户自主注册，是否开放注册由 `system_config('auth.policy')` 的 `allow_register` 动态开关控制；
  - `user_account.student_no` 与 `email` 允许为 `NULL`，仅在非空时保证全库唯一（`WHERE ... IS NOT NULL` 局部唯一索引）；
  - 扩展资料（如 `school`、`major`、`real_name`、`signature`）统一收口在 `user_account.profile`（`JSONB`）中按需扩展；
  - 保留 `password_initialized` 标志（取代旧 `is_logged_in`），用于控制管理员批量创建账号的首次登录强制改密流程。
- **精简 RBAC**：保留 `role`、`permission`、`role_permission`、`user_role` 四张表，权限点仅保留扁平的 API `code`（去除前端菜单树存储），修改角色/权限后须立即失效相关用户在线 Redis Token。

### 2.2 全站过题排行榜与统计强一致性（`user_statistics`、`user_solved_problem`、`problem_statistics`）
- **新增 `user_statistics` 表**：维护 `solved_count`（去重 AC 题数）、`submission_count`、`ac_count`、`last_solved_at`，通过覆盖索引 `idx_user_stats_rank (solved_count DESC, submission_count ASC, last_solved_at ASC)` 支撑毫秒级全站过题排行榜与个人主页统计。
- **细化 `problem_statistics` 计数**：统计 `submission_count`（含 `CE`）、`ac_count`、`wa_count`、`tle_count`、`mle_count`、`re_count`、`ce_count`、`other_count`。
- **数据库事务与一致性要求**：
  1. `rhenium-judger` 不直接连接数据库，评测完成后将结果写回 `judge.result` 队列；`rhenium-api` 消费 `judge.result` 写终态时须在 **同一 PostgreSQL 事务** 内先以 `judge_version` + CAS 条件抢占终态（`UPDATE submission ... WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7) RETURNING ...`），防止 RabbitMQ 重投或重判乱序双倍计数；
  2. 竞赛内的 AC 提交**正常计入** `user_solved_problem` 与 `user_statistics`；
  3. 仅当某用户某题从“未 AC / 无记录”首次变为 `is_solved = TRUE` 时累加 `user_statistics.solved_count + 1`；
  4. 全部统计递增采用 `INSERT ... ON CONFLICT DO UPDATE` 原子累加，禁止先查后算；
  5. **重判（Rejudge）**：禁止旧版的 `-1` 反向扣减，改为重置 `submission.status = PENDING` 并由异步校准 SQL 按 `submission` 事实表 `COUNT(*) FILTER (WHERE ...)` 幂等重算覆盖。
- **Redis 缓存一致性要求**：
  - **个人统计（`rhenium:user:stats:{uid}`）**：`rhenium-api` 消费 `judge.result` 提交事务 `COMMIT` 后发送 `DEL` 并触发 Redis Pub/Sub 失效各 `rhenium-api` 实例本地 `moka` L1 缓存；
  - **全站过题排行榜（`rhenium:user:rank:page:{page}`）**：采用 `15s` 短 TTL + `moka` Singleflight 请求合并，避免提交高峰频繁清榜引发缓存击穿。

### 2.3 题目合并样例与缓存版本号（`problem`、`problem_case`）
- **样例合并**：原 `input_examples` + `output_examples` 合并为 `problem.examples`（`JSONB`，格式 `[{"input":"...","output":"..."}]`），前后端支持任意组样例展示而不限制单组。
- **评测模式保留**：保留 `judge_mode`（`default`、`spj`、`interactive`）与 `spj_code`、`spj_language`。
- **版本化缓存**：每次修改题目限制或更新测试点（`problem_case`），事务内递增 `problem.judge_version`，`rhenium-api` 按 `rhenium:problem:{pid}:judge:v{version}` 无锁读取配置并打包至 `JudgeTaskMessage`；`rhenium-judger` 依据消息携带的 `judge_version` 读取本地挂载测试点文件，不直连 PostgreSQL 或 Redis 业务缓存。

### 2.4 竞赛准入拆分与赛内独立时空覆写（`contest`、`contest_problem`）
- **明确权限与可见性分工**：
  - `contest.access_mode`（`'public' | 'protected' | 'private'`）：控制谁能报名/参加；
  - `contest.is_visible`（`BOOLEAN`）：控制整场竞赛是否全局下架隐藏（`false` 时普通用户列表不可见且拒绝进入）；
  - 赛程状态（未开始/进行中/已结束）完全由 `start_time`、`end_time` 与当前时间动态计算，不再维护静态 `status` 列。
- **赛内独立覆写时空限制**：
  - `contest_problem` 新增可空 `time_limit_ms`、`memory_limit_mb`、`stack_limit_mb`；为 `NULL` 时继承 `problem` 表默认值，非空时在竞赛展示与判题中**优先使用竞赛内配置**；
  - **缓存防污染方案**：题面与测试点仍复用全局 `rhenium:problem:{pid}:v{version}`；比赛覆写限额单独存入 `rhenium:contest:{cid}:problem:{pid}:limits`；
  - **判题直传**：`rhenium-api` 创建提交时计算生效限额 `COALESCE(contest_problem.*, problem.*)` 并直接写入 RabbitMQ `JudgeTaskMessage`，`rhenium-judger` 无需反查竞赛表即可按赛内限额送入 `go-judge`。

### 2.5 竞赛答疑双表协作流程（`contest_clarification_thread` + `contest_clarification_message`）
- **可见性与权限规则**：
  - 普通选手：仅能查看自己作为 `user_id` 发起的提问会话及回复，可按可选 `problem_id` 针对具体赛题提问，支持持续追问；
  - 竞赛管理员（含创建者、`contest_collaborator` 及超级管理员）：可查看整场比赛的所有提问会话，任意管理员均可参与回复，且共用 `status`（`0=待回复 / 1=已回复 / 2=已关闭`）、`admin_unread_count` 与 `last_replied_by`（防止多管理员同时值班重复回答同一问题）。
- **已读机制**：任一管理员点开会话即清零 `admin_unread_count`；提问选手点开即清零 `user_unread_count`。

### 2.6 系统公告置顶与优先级（`notice`）
- 新增 `is_pinned`（`BOOLEAN`）与 `pin_priority`（`INTEGER`），前台/后台列表统一按 `ORDER BY is_pinned DESC, pin_priority DESC, created_at DESC` 排序；取消置顶只需将 `is_pinned` 设为 `FALSE`，可保留原优先级数值以便日后恢复。

### 2.7 动态系统设置（`system_config` + 本地磁盘图片）
- **混合存储分工**：
  - **文本/开关/图片 URL**：存 `system_config` 表（`key` 主键 + `value JSONB` + `is_public`），如导航栏系统名称（`site.basic`）、开放注册开关（`auth.policy`）、首页 Banner 列表（`home.banners`）；
  - **图片二进制文件**：上传至共享磁盘 `/data/rhenium/upload/site/...`，由 Nginx `/upload/` 直接静态分发，库中仅保存访问 URL。
- **缓存热更新**：`is_public = TRUE` 的配置聚合缓存于 Redis `rhenium:system:config:public` 与进程内 `moka`；后台修改配置提交事务后同步失效 Redis 并通过 Pub/Sub 通知所有 API 实例刷新。

### 2.8 统一系统错误日志（`system_error_log`）
- **采集范围**：仅异步记录 `api`（未预期 HTTP 500 内部异常）与 `judger`（判题系统崩溃、沙箱 `go-judge` 通信失败、MQ 死信）两类系统级错误；**不记录**正常业务校验错误或普通判题状态（WA/TLE/CE）。
- **排查联动**：记录与 `ApiResponse.trace_id` 一一对应的 `trace_id`、`error_code`、`detail`（完整错误链/堆栈）、结构化上下文 `context JSONB`（API 请求 URI/IP/用户 或 提交 ID/题号/节点名）以及后台人工处理状态 `is_resolved`。
