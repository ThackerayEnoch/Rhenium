# Design

## Context

审阅基线为 Rhenium `master` @ `8cfd4e5e3950f68ef78436e07711662f74dbe39c`。需求边界来自 `docs/schema-and-requirements.md` §一、§2.1–2.4 及归档 Batch 1。主规格是本次 delta 的合并基准。活动 `restore-classic-admin-problems` 和 `restore-classic-admin-contests` 记录已迁入页面，后者的 ID 创建人和空统计占位是 V08C 当时的契约边界。Batch 2 归档时由负责人协调这些活动 delta 的对应段落，防止将旧口径同步回来。

### 当前 Rhenium 证据

| 面向 | 观察与可复核位置 |
| --- | --- |
| 题库请求与权限 | `backend/apps/rhenium-api/src/main.rs:166–191` 在登录层挂载两条列表，游客语义不适用于公开题库。 `backend/crates/rhenium-problem/src/problem/mod.rs:32–69,114–133` 的后台列表要求 `problem:view:all`，公开只向无该权限者显示公开题。 `problem/catalog.rs:61–168,296–315` 共享过滤、计数和投影，分页内层及最终结果皆 ASC。后台筛选包含创建者和判题模式。 |
| 题目身份与契约 | `db/migrations/0001_init.sql:35–49,287–319` 有账号昵称和题目四个审计列，且每次更新题目行触发 `updated_at`。`backend/crates/rhenium-problem/src/problem/service.rs:259,345` 创建写两种 actor，编辑写 `updated_by`；`testcase/service_helpers.rs:133–141` 的单独 testcase 写入路径只增题目的 `judge_version`，也会触发 `updated_at`。所以现有 actor 和时间不能保证来自同一个最后操作。 `problem/dto.rs:38–57,114–120,176–186` 当前共享列表及后台详情字段；生成的 `contracts/openapi.json:1667–1741,4320–4378,13242`、`frontend/src/api/generated/schema.d.ts:3513,4912,6313` 显示两条列表都返回共享页，缺四项展示字段。 |
| 题目与选题消费者 | `frontend/src/features/admin/problemApi.ts:5–9,23–38`、`problems.ts:62–105` 和 `themes/classic/pages/admin/problem/ProblemList.vue:94–106` 现有标题路径、四个空列和后台分页。 `features/admin/contests.ts:476–499` 的选题器有 `problem:view:all` 时也用后台页，否则用公开页。 `themes/classic/pages/admin/problem/{ProblemCreate.vue:1–8,ProblemEditView.vue:1–13,ProblemEdit.vue:55–60,135–138,200–267,ProblemJudgeSettings.vue:2–110}` 共用编辑器，界面「评测数据」绑定 `judge_case_mode`，题面样例和 testcase 文件是独立功能。 `features/admin/problemEditor.ts:18–40,58–104,115–137` 有活跃 checker 校验、编辑回填和禁用保存条件。 |
| 比赛列表与表单 | `backend/crates/rhenium-contest/src/contest/catalog.rs:11–39,63–88,129–150` 的后台页已有创建者 LEFT JOIN，昵称和用户名缺账号时为空字符串，排序是开始时间 DESC／ID DESC。 `contest/dto.rs:38–57`、`contracts/openapi.json:12–86,10932`、`frontend/src/api/generated/schema.d.ts:2857,4094` 已有昵称。 `frontend/src/themes/classic/pages/admin/contest/ContestList.vue:114–142` 仍显示 `creator_id`。 `themes/classic/layout/admin/{menu.ts:39–43,BreadcrumbNav.vue:29}` 和 `ContestList.vue:5` 是可见「作业」文案。 `ContestForm.vue:145–195,274–285,325–392,482–505,653–655` 是高级候选区、两层弹窗和保存连接点。 |
| 比赛保存权限 | `backend/crates/rhenium-contest/src/contest/mod.rs:49–108`、`management.rs:44–98`、`shared.rs:74–110`、`participants.rs:82–176` 区分创建、FullManage 核心／协作者写入与管理者名册写入，名册写入另需更新权限前缀。 `frontend/src/features/admin/contests.ts:148–156,169–193,333–411` 负责回填及分步保存。 `contest/validation.rs:9–95,110–140` 负责服务端赛程、标题、语言、题单边界与引用校验。 |
| 统计权限与现有口径 | `backend/apps/rhenium-api/src/main.rs:206` → `backend/crates/rhenium-contest/src/lib.rs:36–46` → `rank/mod.rs:27–32,52–65` 在认证后台挂载，经过 `contest/mod.rs:81–101` 及 `backend/crates/rhenium-auth/src/authz/rules.rs:37–47,234–246` 的组合门控，再经 `rank/service.rs:136–157` 的资源 StaffView 判定。逐题查询按 `display_seq`，左连在赛程闭区间内的当前赛题提交；总量查询分别数名册、提交者、提交数和 AC，且关联题单。当前总量查询在存在悬空题单引用时与逐题 INNER JOIN 的范围可能不同。 |
| 统计能力与缺口 | `db/migrations/0001_init.sql:484–503,526–556,675–697` 已有赛程、当前题单、报名、按赛／题／用户标记的提交、创建时间及判决；无班级，也没有退出名册历史时间线。 `backend/crates/rhenium-core/src/judge.rs:10–24,50–52` 定义 6 个单独判决及其他状态。 `rank/dto.rs:41–69` 和 `contracts/openapi.json:645–667,11323`、`frontend/src/api/generated/schema.d.ts:2963,4399` 已有逐题 MLE／other、四项总量，缺趋势和学生明细。 `frontend/src/features/admin/contestApi.ts:74–79` → `contests.ts:527–539` → `themes/classic/pages/admin/contest/ContestStatistics.vue:19–64,80–132` 只画五种柱段，趋势和学生为空位。 |
| 已有测试和边界 | `backend/apps/rhenium-api/src/router_tests.rs:870–1052,1063–1242` 对读写及生成 OpenAPI 安全声明有回归；`tests/polish_classic_block1/projections.rs:189–224` 目前对两路径共用 ASC 预期，按端点调整排序断言，继续逐 ID 验证 AC 优先、RE 兜底及 CE。 `frontend/e2e/admin-contests.spec.ts:158–232` 夹具创建时手动设为不同天，`:235–270` 夹具断言旧占位，`:273–385` 覆盖部分写入及 roster-only。 `frontend/e2e/admin-problems.spec.ts:68–186,401` 与 `ProblemJudgeSettings.test.ts:128–180` 覆盖编辑及编译当前草稿。夹具代表合成数据。 |

### 旧站证据

在与 Rhenium 同级的只读归档源码定位旧站。Vue 路径为 `../Distributed-OnlineJudge-Vue-main`（`package.json:2–3` 为 `wcfs-vue 0.0.0`），Java 路径为 `../doj-business/contest-service`（上层 `../pom.xml:8` 为 `1.0-SNAPSHOT`）。两处无可解析的本地 Git HEAD。以下范围来自实际挂载组件、HTTP 调用和服务数据流。

- `src/admin/routes/adminRoutes.ts:154–157` 挂载 `src/admin/components/contest/HomeworkStatus.vue`。组件 `:10–17,20–42,44–87` 显示四卡、题目表、并排柱图和折线图，以及 ID／姓名／AC／完成率／尝试次数表。 `:101–106` 的初始常量是占位，`:229–263` 把响应映射到真实显示的字段，`:115–175` 只绑定 AC／WA／RE／CE／TLE，横轴为 5% 到 100%，并配置按索引 tooltip。旧「新增」「眼睛」按钮没有绑定操作，AC 链接沿用旧提交 URL。
- `src/admin/api/contestAPI.ts:125–129,174–176` 调用 `GET /api/c/admin/contest/statistics?cid=…`，Java `src/main/java/com/doj/controller/AdminCreateContestController.java:144–148` 具管理访问注解。 `src/main/resources/mapper/ContestRecordMapper.xml:44–54` 按比赛读旧 `contest_record` 与 `judge`；`ContestUserMapper.xml:32–48` 区分名册／班级与实际提交用户。
- `src/main/java/com/doj/service/impl/AdminCreateContestServiceImpl.java:571–629` 装载旧记录、题单和学生，公开赛使用提交名单，旧班级筛选可生效，卡片按旧分母计算。 `:631–656,668–679` 学生 AC 对题去重，尝试只计到输入记录顺序中的首次 AC；记录查询无显式排序。 `:682–722` 计算 20 个赛程百分比桶，从判题记录里的提交时刻取桶，精确在赛末的索引等于 20 被遗弃。桶数组预填零。此为旧实现证据，不能由 Rhenium 事实表反推旧站实际运行数据。
- `frontend/docs/v08c.md:10–24,32` 记录旧／新 Chrome 同角色与视口比较及隔离接口响应。没有读取旧站或 Rhenium 的真实部署、凭据或个体记录。本次统计数据证据限于查询、契约、界面绑定和现有合成夹具，无实际分布、历史脏数据规模或负载测量。

### 保存无请求的复现

`frontend/src/features/admin/contests.ts:116–119` 用同一个整点初始化两个日期，`:295–327` 先验题单再判断 `start >= end`，命中便写入 `action.error` 并提前返回，直到 `:333–356` 才会调用创建。 `ContestForm.vue:9–17,274–285,653–655` 已接保存事件，现有错误在页面顶部，长表单底部操作时可能在视口外。 `contestApi.ts:28–30` 确认实际客户端目标为 POST。隔离探针转译并调用基线 composable，使用真实 Vue ref、合成语言／题单和创建函数替身。默认等时且其余有效时返回 false、捕获错误且 API 调用为零；只改结束时间后一小时，返回 true 且调用一次。现有 Playwright 成功例主动改了日期，因此绕过此条件。探针确认默认值足以触发问题，证据覆盖该路径和前端校验，未验证用户报告当时的浏览器状态或实际网络服务。

## Goals / Non-Goals

- 让排序、字段来源和统计口径在正常页面和 API 入口一致。保持对旧响应和局部回退的可用性。
- 权限继续由 API 执行，沿用数据库表与事实来源。提交统计不引入双写、后台任务或独立缓存。比赛写入事务、赛题限额、正式排行榜、代码和原始评测数据权限沿用现机制。

## Decisions

### 1. 后台题库列表

在 `rhenium-problem/src/problem/{catalog,dto,mod}.rs` 为两个入口选择固定 SQL 排序。分别在 LIMIT／OFFSET 前以及外层应用相同方向，用现有绑定与公共投影，管理员的两个 `LEFT JOIN user_account` 放在已分页集合之后。nickname 用 trim 判空，账号缺失或空白返回 null；题目仍计入页和总数。保留原过滤和分页参数／默认／校验上限、用户状态、逐题统计和标签，不允许客户端通过参数改变方向。保持 offset 分页，跨请求并发插入可能使位置移动。

后台单独登记 `AdminProblemPageDto` 和项 DTO，复用原项 JSON 字段并增加 `created_by_nickname`、`updated_by_nickname`、`created_at`、`updated_at`。不需要把 actor ID 扩充到列表，已有详情的 ID 继续供所有权检查。公开列表与创建／编辑写入响应继续使用原契约。API 注册和契约生成一并更新。`frontend/src/features/admin/{problemApi,problems,contestProblemSearch}.ts` 使用生成的类型。选题器只依赖两种结果共同的字段，因此走后台端点时随其 DESC。Block 1 首次触碰基线 541 行的 `contests.ts`，同块提取表单与选题查询。 `ProblemList.vue` 按服务端结果渲染，标题沿用命名详情路由，加明暗主题蓝色与键盘焦点。时间按现有本地日期显示习惯格式化，缺失、解析失败及空昵称显示 `—`。按已批准的 A，修改者昵称来自最后核心配置编辑人 `updated_by`，修改时间来自题目行 `updated_at`。界面提示二者可能来自不同操作。用例写入推进题目行时间时，展示仍保留最后一位核心配置编辑人。避免使用用户名代替题目昵称或历史默认账户值来推断身份。

### 2. 题目高级设置

仅共享 `ProblemEdit.vue`、`ProblemJudgeSettings.vue` 与 `features/admin/problemEditor.ts` 的呈现／表单状态调整。用可键盘控制的折叠区，绑定同一 draft，折叠不会调用切换判题模式或初始化。常用的题面、样例、时间／内存、可见性、语言与标签继续外显。高级区内保留原 mode 条件、checker 弹窗与「评测数据」单选等语义。独立 testcase 管理路线仍面向已建题及具备 testcase 权限的人员。将当前影响保存的各项校验暴露为可定位的错误；若高级字段有错，从保存操作展开、定位并告知，无法由既有错误码定位的服务端错误保持全局可见且保留草稿。不硬改服务端错误信封，不放宽 `problem:create`、`problem:update`、所有权、checker 编译或独立 testcase 权限。

### 3. 比赛管理与保存

Block 3 将两个弹窗从 `ContestForm.vue` 提取。`ContestLineupDialog.vue` 管理已选赛题的搜索、输入和确认，`ContestProblemPicker.vue` 通过 Block 1 提取的选题查询模块查题库，独立维护跨页临时选择；确认才将选择交回题单。`contestForm.ts` 经 `contestLineup.ts` 持有并提交同一份题单草稿，表单编辑／复制回填沿用该入口。文件行数门槛和各块回归见 tasks 中 `PLAN47B2-独审-01`。

`ContestList.vue` 使用已有 `creator_nickname`，空白时依次用 `creator_username` 和 `—`，保持列表范围和分页。`layout/admin/{menu.ts,BreadcrumbNav.vue}` 与相关 Classic 受影响界面替换用户可见旧称（含控件可访问名称）。保留用户输入和内部 `Homework` 标识、现有公开路由与 Excel 名称行为。选中题目表中收窄 ID、顺序及三种限额列，题库表收窄 ID 列并留出标题宽度；窄屏容许表内滚动和标题换行，数值输入保留可访问标签。两层弹窗各自去掉难度列，选择、搜索、过滤、分页、序号及限额覆写规则保持。

`ContestForm.vue` 将 `hide_admin_in_rank` 和协助用户输入、解析反馈纳入高级区；新建、编辑、复制初次打开时收起，绑定继续由 Block 1 提取的 `features/admin/contestForm.ts` 管理。默认仅空白创建把结束设为原默认开始的 UTC epoch 毫秒加两小时，在本地日期控件显示，跨 DST 仍是两小时。编辑／复制加载后以服务端的两端 UTC 还原，手动修改一个日期时保留另一值并即时提示失效区间。按权限为核心保存、名单保存分别校验，明确缺标题／语言、无效日期、密码、题单及限额；出现隐藏协助者相关错误时打开高级区。为现有 action 错误加靠近保存的可访问反馈，聚焦首错。只有本次确认的创建成功才导航，busy 锁防并发双击，网络不明提示先核对列表，不自动重发 POST。保留核心／协助者／名单分步提交提示、已确认动作及名单重试；代码分享与评测结果可见性从原写入逻辑继承。沿用 `POST /api/admin/contests`、`PUT /api/admin/contests/{id}`、协作者和名册接口及各自 permission，不改 DTO。旧完整配置可见性写入仍缺版本前置条件，本批范围不引入并发协议。

### 4. 比赛统计

| 组件 | 同一场比赛的事实口径 |
| --- | --- |
| 基准提交集 | `submission.contest_id` 等于当前比赛，`problem_id` 在当前且有主表行的题单内，`start_time <= created_at <= end_time`。每条 submission 主键计一次；依当前状态归类，重判不增加提交次数。保留闭区间，与旧 Rhenium 统计相符。无榜单隐藏筛选；赛程／题单变更后按当前配置重算。对悬空题单行，统一排除在提交口径之外以对齐逐题与总量。 |
| 汇总卡与逐题表 | 报名人数为当前 `contest_user` 数，活跃提交人数为基准提交集去重 user_id，总提交与总 AC 分别为行数与 status=0 的行数。逐题同口径计数；通过率为 AC 提交次数／总提交次数，分母零显示 0.00%。 |
| 堆叠柱图 | 每赛题 AC=0、WA=-1、TLE=1、MLE=2、RE=3、CE=-2；其他包含所有其余状态，例如 CE 以外的负值、系统错、待判／编译／判题、投递失败和未知历史值。tooltip 按题号／标题逐项显示计数（含零）及总数，给 keyboard／辅助技术提供等价文本，可复用逐题表展开。图用已安装 Chart.js，沿用 Classic 图表布局，并在当前版本的 `plugins.tooltip` 下配置索引模式。旧配置键 `plugins.tooltips` 只作为迁入痕迹。 |
| 提交趋势 | 取完整计划赛程，按同一事实集的 `created_at` 分桶，以百分比作轴。设 `D` 为正的 UTC 微秒差，`N = min(20, D)`，边界 `B_i = start + ceil(i × D / N) 微秒`。前 N−1 桶为左闭右开，末桶额外含 end；较短历史数据仍无重复边界。存储与返回使用户能判定同一 UTC 瞬间，tooltip 明示 UTC、区间及总计。长赛按赛程等比例拉宽，每场最多 20 点，无时区／DST 偏移；当前进度之后的空段也返回零。已知非法赛程返回趋势不可用，不影响卡片。 |
| 学生明细 | 当前名册 ∪ 同口径提交者，按 `user_id` 去重；包括零提交报名者与移出名册的有提交者。按用户计全部尝试（包括首次 AC 后），按有 AC 的不同现行赛题计 AC／解题数，完成率为解题数／有效题单数，分母零显示 0.00%。明细身份字段为站内 ID、username、nickname 三项，账号缺失仍保留 ID，文本列显示 `—`。无需恢复旧按钮或增加明细跳转、学号、真实姓名或邮箱。 |

**契约与访问。** 在 `rhenium-contest/src/rank` 给现有 `GET /api/admin/contests/{id}/statistics` 增加可空或可缺失的 `trend`（每桶 `start_at`、`end_at`、`submission_count`，最后一桶含右端）与可缺失的 `can_view_student_statistics`，既有字段和 StaffView 权限继续可用。用单独的 `GET /api/admin/contests/{id}/statistics/students?page=&page_size=` 返回含 `PageData<ContestStudentStatisticsDto>` 字段的学生页，项含 `user_id`、nullable `username`／`nickname`、`solved_count`、`submission_count`；页级额外分母为 `problem_count`，例如响应 `{ items, total, page, page_size, problem_count }`。用 `PageQuery` 的校验习惯，默认 1／20，大小 1–100，按 solved DESC 然后 user_id ASC，超出末页返回空项与同一响应的总数。复用平铺 query 和标准信封、401／403／404／400 语义。先应用现有后台读门控，再用 StaffManage 及实际资源权限判定，按申请者和比赛核验，即使 UI 曾显示能力也重新判定。合法角色为进入现有组合门控的 FullManage（含超管）或该场 Collaborator，纯 Viewer 保留汇总页，create-only、其他场管理员、普通参赛者和匿名无法读取身份。明细成功响应 `Cache-Control: private, no-store`，不进共享缓存或前端持久化，也不把身份数据带入聚合／公开响应、日志或官方排榜。通过 `backend/apps/rhenium-api/src/openapi.rs` 注册并同步两份生成物。前端入口为 `features/admin/{contestApi,contestStatistics}.ts` 和现有 `ContestStatistics.vue`，学生分页独立加载，清理切换比赛／过期请求，拒绝或未开放时不影响卡片和图。

**查询边界。** contest crate 在 `rank/statistics.rs` 执行统计查询，将汇总、逐题和趋势聚合到同一响应，尽量推 PostgreSQL 按时间及 user ID 处理，只取页面投影。现有汇总与逐题是多条查询；实施以单语句或只读 repeatable-read 快照使每次聚合请求的 totals／逐题／趋势可对账。学生的分母、分页数量和行也在该请求内共享快照。聚合与名单分请求，在活跃比赛并发写入时反映各自读取时点。沿用绑定参数、索引和只读表关联，避免 N+1 和全量结果搬到浏览器。用隔离库较大赛程和高提交量夹具观察计划，只有实际需要新索引才更新 Change 并审阅迁移；本方案不要求写表、迁移或引入 Redis 统计缓存。

## Risks / Trade-offs

- 后台排序是有意改变的使用体验，连带调用该端点的特权选题模式。公开 ASC 及非特权 picker 分别断言，多页验证同一过滤集。
- 现有身份字段有历史缺失，且题目更新时间可能晚于最后配置编辑。用外连接、明确的空值和字段口径处理。不存在可证明的历史“真值”回填。
- 趋势显示的是当前题单与时间窗统计。改题单后旧题提交不进入当前统计；other 会随判决推进重新归类。保留刷新失败可见状态，避免将暂不可用画成 0。
- 现有 V08C 统计 E2E 夹具四卡 24／18／73／9，单题有 20 次提交并只表示展示绑定，无法作总量勾稽数据。实现需更换为闭合夹具，再用合成数据库验证同一快照与身份隔离。
- 既知基线债务来自 Batch 1 归档 `tasks.md:42–52`，`frontend/src/app/App.test.ts:128,152` 两条登录墙重定向失败和 `frontend/e2e/classic.spec.ts` 匿名路由债务。实施时重新核实当前基线。保留 Batch 1 #1–5、#11、#18／24／25 与已归档排行榜窗口／身份、试题进度语义。

## Migration Plan

1. A–D 的批准记录为 e893。由 GPT6.3 复核本次修订，收到实施派单后按验收块交付。后端先发布接口及生成契约，前端随后消费。后台列表旧客户端仍读原字段，顺序随 API 改变；新 UI 接旧后端时用 `—` 处理缺失字段。比赛表单和管理文案可独立部署或撤回。
2. 旧统计客户端继续读取旧字段；新 UI 在旧服务只显示已有汇总、逐题与已提供判决，趋势／明细缺失时明确不可用。明细失败单独呈现并支持重试。回退前端可恢复旧图；独立回退后端时兼容分支接管。不回填，不需要数据库回滚。
3. 实施时显式 `make sync-contracts`、审查 diff，再 `make verify-contracts`。按任务检查静态契约与数据库、浏览器行为后再同步主规格，复核 V08C 的旧说明，然后才可走归档。

## Owner Decisions

Owner 通过 `e893` 批准 A–D 的全部推荐口径。以下决定已落实到对应 delta 和实施验收。

| 项 | 已批准的口径 | 验收 |
| --- | --- | --- |
| A．题目修改人和时间 | 直接展示 `updated_by` 对应的最后核心配置编辑者昵称，以及 `updated_at` 记录的题目行更新时间。 | 独立用例维护推进题目行的更新时间，昵称仍为最后核心配置编辑者。两字段在界面上说明各自来源。 |
| B．趋势 | 按完整计划赛程的 UTC 百分比分桶，每场最多 20 桶；保留 Rhenium 现有闭区间口径。进行中和长赛沿用同一规则。 | 内部边界计入右侧桶，赛末计入末桶，空桶为零，桶计数之和等于同一响应的总提交数。 |
| C．学生行与尝试 | 当前名册与同窗提交者并集，计全部尝试以及按题目去重的 AC。管理员隐藏规则作用于原正式榜。 | 零提交名册用户、名册外符合口径的提交者和符合口径的管理人员按相同规则入表。正式榜与 Batch 1 Excel 保持原有排除行为。 |
| D．身份与权限 | 学生明细仅给通过现有组合门控的该场 FullManage 和 Collaborator，身份字段仅为站内 ID、username、nickname。`contest:view:all` 单独权限只开放汇总。 | 直接请求亦执行资源权限检查。明细按页返回，不进共享缓存，聚合响应不含学生行。 |
