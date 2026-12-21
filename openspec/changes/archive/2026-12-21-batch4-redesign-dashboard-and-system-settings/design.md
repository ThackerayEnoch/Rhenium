# Design

## Context

基线为 `master@9e41215b4b25290db673d04e2b2f659e1cfe7e2e`。以下「源码」指该提交的静态观察，「测试」指读过测试源码或既有记录，「方案」指需审阅并在后续实施验证的行为。需求依据为 `docs/schema-and-requirements.md:11–17,28–37,75–80` 及 Q5。第 2 轮按 Owner e909 固化强制版本和反馈附件边界，落实 PLAN47B4-独审-01 与 PLAN47B4-独审-02。

## Goals / Non-Goals

在既有 Classic 壳内提供可读、可访问的监控摘要，给运营人员可恢复、可并发保存的动态设置。判题协议与隔离部署边界继续由现有判题规格负责。设置只管理已列明的站点及自助功能。

## Decisions

### 1. 源码与契约证据

**判题。** API 在 `backend/apps/rhenium-api/src/main.rs:90–96,113–119` 装配一个内部 Judger URL 和结果消费者。练习及竞赛共用 `backend/crates/rhenium-submission/src/submit/mod.rs:20–52`，`submit/service.rs:94–179,185–244` 按有效题目/赛内数据持久化、维护 Redis 进度/排队并确认投递 `judge.task`。队列名见 `backend/crates/rhenium-infra/src/mq.rs:17–24`，任务结构见 `backend/crates/rhenium-core/src/judge.rs:150–195`。在 `backend/apps/rhenium-judger/src/main.rs:19–44` 装配 `HttpGoJudgeClient`，`src/consumer.rs:13–75` 消费、执行并投递进度及终态至 `judge.result`，`src/executor/dispatch.rs:17–40,138–195` 的分派为普通、SPJ、交互。API 的消费者入口见 `backend/crates/rhenium-submission/src/consumer/mod.rs:85–112`，单调推进和终态 CAS 见 `consumer/handler.rs:66–91,148–195`。配置模板 `deploy/compose.dev.yml:94,132` 与 `deploy/compose.prod.yml:63,99` 分别设置 go-judge 与 API 所见 Judger 的内部地址。仓库内 `config/api.example.toml:8–12,64–72` 和 `config/judger.example.toml:8–25` 给出同一职责的本地模板。该链路支持独立部署自管执行器，未发现第三方 OJ 代提交、账号或结果轮询路径，需求基线明确裁剪 Virtual Judge。按 `docs/judger-domain-design.md:14–28,129–162` 保留独立 VM/主机的判题部署边界。内部 HTTP 跨进程连接属于自管判题健康。

**监控路由。** `backend/apps/rhenium-api/src/routing.rs:79–82,188–198` 挂载 `/api/admin/monitor`，先认证再执行 `monitor:view`，`backend/crates/rhenium-monitor/src/lib.rs:56–77` 的相对路径包含 `/overview`、`/system`、只读诊断，处置层另加 `monitor:manage`。`overview/service.rs:38–74`、`system/service.rs:15–37` 注解对应 `contracts/openapi.json:1427,1515` 的 `monitor_overview`、`monitor_system_health`，生成绑定见 `frontend/src/api/generated/schema.d.ts:376,408,3456,4042`。OpenAPI 的 Cookie/Bearer 字段表示认证方式，细粒度权限以挂载为准。Classic `features/admin/monitorApi.ts:18–55` 已使用生成绑定，`monitor.ts:12–25` 挂载时用浏览器 UTC 偏移同时读取四个资源，当前没有定时刷新。现有 `themes/classic/pages/admin/monitor/DashboardView.vue:158–317,526–614` 混有遗留空行和无来源的可选展示字段。

**采样时钟。** 概览日桶为固定偏移本日，`tz_offset_mins` 缺省 0，合法 -720 至 840。启用 v2 读时，跨实例共享 `(tz,day)` 锁定缓存至多 3 秒、实例本地再至多 2 秒，两级截断至该偏移午夜。禁用 v2 则直接装载，并防止跨日返回旧聚合。Overview 在主聚合之外并发实测 Judger。依据 `backend/crates/rhenium-monitor/src/overview/service.rs:20–73,151–224,246–305`。系统健康本实例 5 秒缓存、存储内部 30 秒缓存，两层叠加时存储数据可再滞后至多约 5 秒。PG/Redis 各 3 秒预算，MQ 独立被动探测通道，Judger 探测 2 秒且健康与指标请求并行。Judger 到 go-judge 的可达性本实例另缓存 5 秒。见 `backend/crates/rhenium-monitor/src/lib.rs:29–52`、`system/service.rs:39–87,87–195,196–302`、`backend/apps/rhenium-judger/src/http.rs:82–107`。这些时长描述现有缓存和探针策略，响应未提供服务器采样时间。

**测试证据。** `backend/crates/rhenium-monitor/tests/monitor_domain.rs:37–84,251–284,286–351` 断言 8 个操作及注解、失联、时区与指标解析。实际监控路由权限测试见 `backend/apps/rhenium-api/src/router_tests/monitor.rs:4–92`。现有 V08D 记录 `frontend/docs/v08d.md:42` 报告浏览器 4/4，`frontend/e2e/admin-monitor-notices.spec.ts:122,203` 有权限和局部失败场景。旧记录及测试源码不构成本轮实跑结果。反馈读 API 当前实际挂在登录墙内（`routing.rs:21–30,156–164`），`issue-tracker` 主规格仍描述可选登录。B4 保留现行挂载与可见性检查，向协调者记录该基线规格债务。

**契约计数（PLAN47B4-独审-02）。** 从 `contracts/openapi.json` 提取有效 HTTP 方法的 `(path, method, operationId)` 集合，基线为 91 路径、112 操作、112 个唯一非空 ID，监控子集 8。预期集合只新增 `GET /api/auth/registration-policy`（`auth_registration_policy`）与 `GET /api/system/feature-policy`（`config_feature_policy`），达到 93 路径、114 操作，监控 8 项集合保持一致。联动固定计数分别位于 `backend/apps/rhenium-api/src/openapi.rs:338–379,429–436`（API 与生成器测试目标共享）、`backend/apps/rhenium-api/src/router_tests/contest.rs:205–219`（API 路由分层测试），以及 `backend/apps/rhenium-api/tests/live_e2e/support.rs:3–31`（第 30 行断言真实服务响应的操作数）。用同一操作集合核对生成物与隔离实服返回，计数只是集合断言的一部分。

### 2. 仪表盘布局及取值

Classic Vue 单路由，TypeScript 逻辑放 `features/admin/monitor*`，Tailwind 按容器宽度成列，使用既有 PrimeVue Card、Button、Message、Tag、Chart、Dialog 与 DataTable。缩窄时保持阅读和键盘顺序。信息顺序如下，详情在同页折叠区或对话框。

```text
管理仪表盘        本地日 UTC±HH:MM   [刷新]
今日提交 / 通过 | 待处理队列 / 卡住 | 进行中比赛 | 未解决错误
近 24 小时趋势   | 今日判定与语言分布（可切换数值表）
活跃比赛         | 系统健康（自管判题、队列、数据库、Redis、存储、API）
[站点规模] [最近错误] [最近操作]    窄屏按上述顺序纵排
```

| API 指标 | 当前生成字段及实际来源 | Classic 展示和单位 |
| --- | --- | --- |
| 今日和历史提交 | `summary.today_submissions/today_accepted/total_submissions/total_accepted`，SQL `submission.created_at` 本地日或全量，AC 为当前 `status=0`，两类均计入练习和比赛 | 首屏「今日提交」「今日通过」，详情列历史提交/通过，单位份，禁止解释为独立人数或判定完成时刻 |
| 账户和题目 | `total_users` 为账户总行数含停用，`total_problems/public_problems` 为全题及 `visibility=1` | 站点规模详情，个。未授权状态不显示缓存值 |
| 在线 | `online_users` 为 Redis `SessionStore::count_online_sessions`，在线 token 索引，超时/失败转成 0。见 `overview/service.rs:268–282`、`backend/crates/rhenium-auth/src/session.rs:807–815` | 本轮省略。要展示需另外设计可区分失败的契约 |
| 消息与卡住 | `pending_queue_length` 为被动探测 `judge.task` 的待取消息，失败为 null。 `stuck_count` 为中间状态超过 300 秒的候选数，候选数 1–200 且 Redis 可用时剔除版本匹配的新鲜进度。超过 200 或 Redis 失败时可能回退到数据库候选数。见 `overview/service.rs:268–299`、`stuck/service.rs:45–76,94–150` | 「待取消息」单位条，null 显示暂不可用。卡住单位份，可用键盘打开现有只读端点，注明 300 秒口径及两端独立采样。详情默认读前 50 条候选，Redis 过滤后可更少。概览数字是排查线索，允许与详情条数不同 |
| 未解决错误 | `unresolved_error_count` 是 `system_error_log.is_resolved=FALSE` 全数 | 条，指向最近错误。保留按 ID 读取详情，列表数量与全局计数避免混用 |
| 今日判定 | `today_verdicts` 的 13 个实际状态字段，同本地日和当前提交状态，含中间态。见 `overview/dto.rs:29–44`、`overview/queries.rs:52–65` | 按状态显示计数，空分布显示「今日暂无提交」。如显示百分比，以这组计数之和为分母，0 时省略比例 |
| 今日语言 | `today_languages` 按 `language_id` 分组，经 language 左连接，带 `language_name/submission_count/accepted_count`，含历史停用语言 | 显示实际返回项和提交/通过数，未知语言以返回名称和 ID 表达 |
| 小时趋势 | `hourly_trend[].hour_start/submissions/accepted/system_errors`，SQL 以当前数据库小时及此前 23 个整点聚桶，补 0，系统错误合并状态 4 和 10。见 `overview/queries.rs:78–88` | 标签「近 24 小时」且当前桶未完结，RFC 3339 时间转换至浏览器时区，按原桶读取，禁止按今日窗口重分桶。单位份 |
| 活跃比赛 | `active_contest_count` 全数，`active_contests` 可见且 `start_time <= now < end_time`，最多 20 项按结束时间/ID；`contest_id/title/end_time/remaining_secs/pending_submissions/unread_clarifications`。见 `overview/queries.rs:19–33,90–99` | 展示标题、绝对结束时间、响应时剩余时长（秒格式化）及处理中/待处理答疑数。答疑数是线程管理员未读总数。超出列表标明上限，明确为运营汇总。标题默认为文本，避免附加竞赛访问要求 |
| Judger 概览 | `online_judgers/total_judgers` 源于配置探针列表及 HTTP `reachable` | 「进程可达 X/Y」，0/0 为「未配置探测」，不作为沙箱健康总结。节点详情以 system 为准 |
| PostgreSQL | `postgres.healthy/latency_ms/active_connections/idle_connections/total_connections/max_connections/database_size_bytes/xact_commit/xact_rollback/cache_hit_ratio/error`，探测 SQL 与 PG 统计 | 主卡状态和探针耗时 ms。详情连接数、库大小（B 换算 MiB）、累计提交/回滚数和命中比（0–1 转百分比）。空值为缺测 |
| Redis | `redis.healthy/latency_ms/redis_version/uptime_secs/connected_clients/used_memory_bytes/used_memory_human/maxmemory_bytes/error`，PING/INFO | 状态、ms，详情版本、运行秒数转换、客户端连接、内存 B 转 MiB。 `maxmemory_bytes=0` 标为未配置上限 |
| RabbitMQ | `rabbitmq.healthy/queues[].name/messages/consumers/dlq_messages_total/error`，task/result 两队列及相应 DLQ 通过被动声明取得 | 逐队列待取条数/消费者数及死信总数，故障时空列表和回退 0 都标「无法测量」 |
| 存储 | `storage.healthy/testcases_bytes/testcases_files/uploads_bytes/uploads_files/truncated` 来自 bounded 本地目录扫描 | 测试点、上传分别显示容量和文件数，截断注明为部分统计，失败时隐藏默认 0，禁止解读为磁盘剩余容量 |
| 自管 Judger | `judgers[].name_or_host/reachable/latency_ms/available_sandbox_permits/extra_metrics/error`。可选 JSON `max_concurrency/active_tasks/uptime_secs/go_judge_reachable/memory_used_mb` | 区分进程不可达、进程可达但沙箱不可达、指标缺失、正常。用时 ms、可用许可/并发/任务为数量、运行时间由秒转换。未知 JSON 忽略。内存字段会把采集失败编码为 0，本轮省略 |
| API | `api.uptime_secs/db_pool_size/db_pool_idle/metrics`。响应实例进程原子计数见 `backend/crates/rhenium-infra/src/metrics.rs:104–155` | 展示响应实例的运行时长、池连接数、近五分钟请求/5xx/超时。累计请求及 2xx/4xx/5xx/超时留在详情，延迟分桶可省略，禁止推算平均延迟或集群总量 |
| 错误及审计 | `GET /api/admin/monitor/errors[/{id}]`、`/operation-logs`，受保护的游标页和错误详情 | 最近错误（至多 50）及最近操作（Classic 请求 50，服务端省略 size 时默认 20），保留独立重试。详情仅以转义文本呈现，并保留对话框键盘关闭及焦点返回 |

概览 SQL 详见 `overview/queries.rs:19–99`，系统字段详见 `system/dto.rs:5–132`。首次加载、真实零、列表为空、未配置、权限拒绝、缺测、可重试失败分别显示文本。刷新采用按资源独立、单资源在途去重。页面可见时概览与系统每 30 秒刷新，也可手动刷新全页，日志仅初载/手动，详情按打开加载。刷新不清空成功内容，短时保留同身份的最近成功数据并注明「上次收到」本地时刻。健康/概览失败立即标陈旧，成功超过 60 秒亦标陈旧。日志按请求失败标陈旧，无自动实时报称。重新可见且超 30 秒刷新当前摘要，偏移改变或跨午夜则重取并清除旧日的今日区，自身趋势和健康可以保留。身份切换、401/403 清除受保护数据且依现有守卫跳转或报无权限。迟到响应不得覆盖新身份、时区、选中错误或更新请求的状态。刷新告知屏幕阅读器时仅播报状态变化，后台轮询不夺焦。

### 3. 设置途径与读写取值

| 配置及默认 | 当前源码与数据 | 方案中的分组和消费者 |
| --- | --- | --- |
| `site.basic`，种子 `Rhenium OJ / Online Judge / Powered by Rhenium` | `db/seed/001_init_rbac_languages.sql:20–40`、`backend/crates/rhenium-user/src/config/dto.rs:35–41`；`AppTopBar.vue:124–126` 和 `pages/HomePage.vue:62–72` 当前硬编码 | 站点基础。登录后站点标题投向经典导航，副标题及页脚投向首页的现有区域。缺失、私有或读取失败时沿用当前静态品牌及页脚，并区分可选字段未配置与表单填值 |
| `home.banners`，种子空列表 | `config/dto.rs:52–65` 的有序 `items[{image_url,link_url?,title?}]`，`config/service.rs:59–83` 限 20 项，校验本地站点图片或 HTTP(S) 地址及安全跳转；当前首页 `HomePage.vue:12–25` 只读静态图 | 首页 Banner。复用 `POST /api/admin/uploads/site` 或现有校验接受的 URL，上传成功先填草稿，单独保存列表后生效，有序手动切换且不自动轮播。空列表沿用现有静态欢迎图。禁用危险链接，标题纯文本，预览/公用渲染复用安全 URL 检查 |
| `auth.policy`，`allow_register=true`、`require_student_no=false` | `backend/crates/rhenium-user/src/auth/mod.rs:65–77,331–393` 直接读取 PG，行缺失默认，现有严格写入要求两个布尔。`features/auth/forms.ts:43–81` 与 `pages/auth/RegisterPage.vue:119–135` 当前将学号当可选 | 注册组，`GET /api/auth/registration-policy` 只投影这两个布尔，公开挂载且 no-store。关闭时直接注册网址仍可读提示并去登录。开启且强制要求时有必填标记、客户端即时校验及服务端 400；注册失败保留非敏感草稿 |
| 新私有行 `site.features`，`allow_avatar_upload`、`allow_profile_update`、`allow_submission`、`allow_issue_feedback` 各默认 true | 现有无四项策略。存 `system_config.value JSONB`，本行固定 `is_public=false`。配置表见 `db/migrations/0001_init.sql:873–892` | 功能开关组， authenticated `GET /api/system/feature-policy` 仅投影四个有效布尔，no-store。浏览/进入受影响页面、恢复可见、成功保存、收到拒绝时重新读取共享功能状态，失败呈提示且保留表单，服务端负责最终判定 |

`GET /api/system/config` 在登录墙内，只提供 `is_public=true` 的行并使用 `config_public` epoch。Classic 品牌和 Banner 复用它。配置路由、数据和缓存见 `backend/crates/rhenium-user/src/config/mod.rs:17–70`、`config/service.rs:86–153`、`backend/apps/rhenium-api/src/routing.rs:22–59,156–175`。现有 API 的 `value` 是通用 JSON，给已知设置结构显式导出生成 schema。未知键保持通用，共享 feature 层对返回结构运行时收窄，视图只用生成类型。注册、能力投影明确列字段，任何原始 JSON、版本、配置描述、身份、私有键或数据库错误都不通过投影返回。

以 `/admin/system-settings` 为组入口，默认落到 `/site`，其余 `/banners`、`/registration`、`/features` 均为该前缀下的子路由。使用现有 PageId、路由守卫、菜单与面包屑：`frontend/src/theme/pages.ts`、`app/routes.ts`、`themes/classic/registry.ts:191–200`、`features/admin/access.ts:7–50`、`themes/classic/layout/admin/menu.ts`。`system_config:view` 才能看菜单、各页及 GET；视图中另有 `system_config:update` 才启用保存及 Banner 上传。直接调用 PUT 独立要求 `system_config:update` 和相应版本条件，权限在事务内复核。页面编辑同时要求两个权限。仅写身份保留 PUT 权限，无法借助设置页、管理 GET、公开投影或 PUT 错误查询管理版本和私有配置。若现有站点或 Banner 键为私有，编辑页显示可见性说明，按已配置的权限保存并保留该标志。站点图片 API 保持 `system_config:update` 或 `notice:manage` 既有组合权限，公告管理员仅有后者时仍无设置写权限。种子 `db/seed/001_init_rbac_languages.sql:130–131,163–177` 授予默认 admin 只读、sysadmin 全权限，复用 PolicyGuard 明确的 sysadmin 规则。配置页不读取生产数据。

### 4. 关闭时的服务端路径

所有门禁作用于有效身份和相应操作。守卫在首次业务副作用之前读取同一主 PostgreSQL 已提交策略。读取完成即为该请求的准入时点，关闭成功后任何新准入读取在所有新实例生效；先前获准、已发队列及进行中的请求继续按原规则完成。保持正常认证、授权、对象可见性、正文上限、同源和既有鉴权顺序，避免通过错误暴露隐藏资源。禁用返回 403 `FeatureDisabled` 及枚举功能标识，保留原业务错误用于其他拒绝；`allow_register=false` 延续 403 `PermForbidden`。读取错误/非法类型对受影响策略返回已脱敏 503 `ServiceUnavailable`，不当作开启。已有符合规则的私有例外和历史读权限继续按原校验。

| Q5 动作 | 普通写路径与门禁位置 | 管理路径、既有读取及客户端 |
| --- | --- | --- |
| 头像上传 | 登录的 `POST /api/users/me/avatar`，`backend/crates/rhenium-user/src/upload/mod.rs:24–40,103–111`、`upload/service.rs:120–190,244–289`。检查早于 `ImageUpload::store`、URL 写入、缓存失效及旧头像删除。当前 multipart 提取仅缓冲内存 | 头像是自助动作，即使 actor 有管理权限也执行开关。当前管理用户 DTO 不提供 avatar 写；保持后台站点图片、题目/比赛图片、旧头像 GET。Classic `features/portal/api.ts:45–63`、`profile.ts:195–235` 与 `ProfileSettingsPage.vue` 给独立提示，保留预览草稿 |
| 昵称及资料 | 登录的 `PUT /api/users/me`，`backend/crates/rhenium-user/src/lib.rs:98–114`、`profile/mod.rs:121–192`，一次阻断该自助资料 PUT 的 nickname/email/profile。开关开启后仍需 `user:update:nickname` 才能改昵称，不开放学生号字段 | `POST /api/admin/users`、`/users/import`、`PUT /api/admin/users/{id}` 仍执行 `user:create` 或 `user:update`、角色层级和原审计。见 `admin/mod.rs:26–41,54–120`、`admin/service.rs:128–144,204–262`、`admin/batch.rs:145–165`。个人 GET、公开资料和普通/首次改密按原规则。Classic 资料保存与头像分别受控 |
| 注册及学号 | 匿名 `POST /api/auth/register`，`auth/mod.rs:331–393`；以同一个解析器服务前置查询和提交策略，关闭早于口令散列和用户事务。强制学号复用现有规范化和唯一约束 | 人工建号、导入、引导账户和既有用户登录/登记/首次改密继续原权限。强制学号限新自助注册，不迁移旧账号学号、不锁现有用户 |
| 提交评测 | 已登录 `POST /api/submissions`，练习、赛内统一受控，含管理员通过普通提交入口。API 装配层只对该 POST 叠加一次准入，放在认证之后、Rust 业务服务使用 Redis 限流和数据库之前；GET 共址照常。配置读取由 `rhenium-user` 暴露给 API，避免业务 crate 间依赖或复制配置 SQL | 保留 `POST /api/admin/rejudge` 的 `judge:rejudge`、作用域与后台补偿，读取/轮询和既有任务走原链路。见 `rhenium-submission/src/lib.rs:36–64`、`rejudge/service.rs`、`consumer/handler.rs:66–91,148–195`。Classic `features/submissions/api.ts:27–49` 及练习/赛内共用编辑器、受控表单保留代码和状态轮询 |
| 问题反馈 | `POST /api/issues`（所有新建）、`PUT /api/issues/{id}` 作者分支、`POST /api/issues/{id}/comments` 非管理分支、`POST /api/uploads/issue`（通用无工单 ID）。参见 `backend/crates/rhenium-user/src/issue/mod.rs:75–95,114–178`、`issue/service.rs:333–414,462–489`、`upload/mod.rs:72–83`。在真实对象授权后、写工单/标签/评论/缓存或图片前判定 | 保留 `issue:manage` 按现有资源授权对已有工单的文字编辑、流转、文字回复及 `DELETE /api/admin/issues/{id}` 和 `.../comments/{comment_id}`。关闭时所有角色，包括管理者和 sysadmin，均禁用新工单附件上传，本批无新管理附件入口。仍按原权限读取历史附件，列表过滤照常。Classic `features/issues/api.ts:19–72` 及 create/detail/images 保留草稿，管理者仍可提交有权执行的文字处置，附件控件单独提示禁用 |

业务快照拒绝要测试 DB、文件、缓存 epoch、排队/状态和限流计数、MQ 发布都无新增或改动，原有请求日志及 HTTP 计数可以记载拒绝。浏览器收到业务拒绝后刷新有效策略并给具体中文文案，不自动重发写请求；重复开启只允许后续动作，用户可用原有草稿重试。服务端角色与分支信息可信，按钮逻辑复用会话权限用于提示。别把读状态的失败解释为开关开启或用户无权。

### 5. 保存、审计和升级

- 扩展有序迁移（当前最后为 `0008_user_fixed_initial_password.sql`，实施前按合流后的编号选择），为 `system_config` 增加单调版本，种子及迁移以 `ON CONFLICT DO NOTHING` 确保四个登记键存在并保留已存值、描述、可见性；新增私有行设上述默认。部署前查重已存在的同名自定义键，遇来源不明或标为公开的 `site.features` 须先由运行方显式安置。公共读取防御性排除保留键，受管 PUT 拒绝把它设为公开。核对 `db/DB_init.sql` 的兼容入口及 `scripts/lib/db-migrate.sh` 实际采用顺序，覆盖新库及已采用 baseline 的升级，禁止重新执行旧种子去修正线上值。读兼容允许缺行/缺布尔成员使用文档默认；合法 false 必须保留，非布尔/非对象不得默认放行。受管 PUT 始终严格校验完整值，已存在的非法结构允许显式修复，预览旧内容并避免后台静默改写。
- **版本来源（PLAN47B4-独审-01）。** 有 `system_config:view` 的身份通过 `GET /api/admin/system-configs` 取得与目标 `key`、值快照绑定的服务端 `revision`。它是数据库正整数版本的十进制字符串，范围 1 至 PostgreSQL bigint 最大值，无前导零或空白。编辑器完整保留原字符串，避免 JavaScript 数值精度损失。保存时原样作为 `PUT /api/admin/system-configs/{key}` JSON 请求体的 `expected_revision`，与该键的 `value` 一同发送。不得用 `updated_at`、公共配置、策略投影或其他键的版本代替。
- **写入权限和结果。** 四个受管键严格要求该版本，缺失或非法为 400 `ValidationFailed`，格式合法但与锁内当前行不一致为 409 `ConfigRevisionConflict`。服务端只要求写权限及合法当前版本。仅写身份可使用由已获授权的读取方为此次操作提供的对应版本，通过 PUT 获得该键本次写入的最小成功回执（仅 `key`），没有管理读入口。对同时有读写权限的身份保留管理 DTO 成功响应。400/409 均不返回当前值、版本或私有元数据，也不修改配置、版本、审计、epoch 或缓存。其他已有键维持既有请求/响应兼容，传入版本时也执行冲突检查。
- 受管页按键分别保存。服务端锁定同一配置行，复核权限及版本，验证完整键值后递增版本。拒绝未知键继续 404，保留其他行、编辑器未管理的元数据以及未修改的本键字段。
- 同事务写 `operation_log` 和 `config_public` epoch，提交成功后才失效 `RedisKey::SystemConfigPublic`。审计含 actor、key、前后版本、改动字段名及开关布尔变化。普通内容避免记录完整 URL、正文或私人值。冲突后保留草稿，使用管理 GET 重读该键值与版本并显示差异，用户明确确认后才以新版本重新提交。重读失败时保留草稿并维持冲突状态。浏览器和调用工具禁止自动重放写入或自动替换版本后写入。保存成功后刷新已提交键及现有本地投影。
- 所有准入、两个策略 GET 和管理读写使用同一写主库，按请求读取，禁止客户端/进程内/Redis 热缓存作为执行依据。前端配置公共文案可继续共享缓存与 epoch，公用查询失败单独提示。策略读取失败只影响对应写入口，管理 GET 仍能请求修复配置，恢复设置不依赖任何业务开关。
- 现有 Banner 上传是独立文件写入和审计，设置保存仅写引用。冲突、取消时保留已上传 URL 显式重用，避免再次上传；无引用文件的通用回收另案。本批切换顺序保护 URL 校验和现有媒体服务。

## Risks / Trade-offs

- `online_users`、Judger 内存及旧 CPU/远程判题值缺少可信展示前提。设计表明确省略项。趋势由滚动实际语义覆盖主规格的含混措辞，与今日分布可以跨日且计数不同。
- 主库每次策略准入多一个主键读取。限制为确需判定的写入及两类窄投影，部署验收记录负载与跨实例读写；主库不可用时只用可重试 503 表达。
- 旧工具若继续提交无版本请求将从切换起收到 400。仓库内 `backend/apps/rhenium-api/tests/live_e2e/journeys.rs:88–108` 有这类旧请求，实施前按迁移步骤盘点并升级。反馈关闭期间的管理文字处置与附件停用需要独立验收。

## Migration Plan

1. 合流以已落地的 Vue 迁移、V05 提交、V06 竞赛、V07 反馈、V08A 管理壳、V08B/C 共用注册表为基线。先同步 `restore-classic-admin-monitor-notices/specs/classic-admin-dashboard` 的 V08D 主规格，再应用 B4 的同名 MODIFIED delta。活动 `refine-classic-operations` 的仪表盘 §1.3 及 `classic-monitor-dashboard` 相关验收纳入 B4，由 B4 一次完成改版与卡住提交只读详情。保留 refine 的排名导出、反馈筛选与其他既有范围，公告继续归 V08D。
2. 先完成隔离数据库升级验证及版本初始化。切换前清点原有 PUT 调用者，包含仓库调用、已知脚本和外部工具，逐一记录身份、权限、版本来源、切换状态。需要自行取版本的调用者仅经显式审批配置 `system_config:view` 与 `system_config:update`，未获批即暂停其相关写入。可由获授权读取方提供该键和合法当前版本的仅写调用仍按原写权限运行。同步切换旧工具、API 和生成契约的前端，所有服务写实例具备强制版本后才开放四个受管键写入，任何阶段均无接受无版本旧请求的过渡窗口。四类开关保持兼容默认，完成 API 全实例门禁切换后开放停用操作。
3. 配置回退用受审同一写入口读取当前版本并恢复上一组明确值，或将内容按各键逐项恢复，审计与 epoch 一同递增。每次运营调整前在受控管理界面保留可核对的前值，以便恢复文案、Banner 顺序或开关。回退前确认要继续禁用的自助功能，必要时保留 API 门禁，仅回退页面；如需回退 API 且旧版本不支持版本门禁，暂停四个受管键的写入，按批准窗口恢复默认行为并确认策略状态。保留向前迁移、已上传媒体、历史记录和版本，避免破坏性回滚。具备设置权限的正常后台凭据负责恢复，受限账号仍先完成首次改密。
