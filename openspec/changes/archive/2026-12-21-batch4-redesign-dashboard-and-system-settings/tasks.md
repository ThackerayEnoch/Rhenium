# Tasks

## 1. 基线与合流

- [x] 1.1 在 GPT6.3 独审及 Owner 人工批准后才实施。按 Owner e909 和合流顺序先同步 V08D 的 `classic-admin-dashboard` 主规格，再核对 B4 delta 可应用。`refine-classic-operations` 的仪表盘 §1.3 和对应行为由 B4 一次实施，保留 refine 其他范围。记录合流及接线状态。重读现行工作区、路由与合流版本，若另一个 Change 先改变接口或路线则更新设计并复审。
- [x] 1.2 按 PLAN47B4-独审-02 提取 `contracts/openapi.json` 的 `(path, method, operationId)` 集合，基线 91 路径/112 操作，预期只增加 design.md 所列两条 GET，达 93 路径/114 操作，监控 8 项、权限 38 项。联动 `backend/apps/rhenium-api/src/openapi.rs:338–379,429–436`、`backend/apps/rhenium-api/src/router_tests/contest.rs:205–219`、`backend/apps/rhenium-api/tests/live_e2e/support.rs:30`。保留唯一 ID、内部判题 DTO 排除、认证声明与真实挂载断言。若合流带来其他已批准操作，按集合说明来源并调整断言。按 3.3 和 5.1 用双目标及隔离实服复验。

## 2. 仪表盘独立验收

- [x] 2.1 首次改动即拆分 `frontend/src/themes/classic/pages/admin/monitor/DashboardView.vue`（当前 710 行）。页面负责布局与诊断入口，拆出摘要/图表与表格切换、系统健康、活跃比赛、错误详情及操作日志组件，保留最近操作 Timeline。删掉旧空占位、远程项、未支持投影及引用。按设计取值表逐指标审查，重点验证真零、null、0/0、组件失败、滚动跨日、活跃比赛截断、卡住数回退与详情差异和健康显示。
- [x] 2.2 在 `features/admin/monitorApi.ts`、`monitor.ts` 复用 typed API，给已有 stuck 接口做只读按需加载，复用兼容的 `requests.ts` 查询能力。覆盖 30 秒可见刷新、60 秒陈旧、时区与午夜过渡、账号/权限隔离、区块单独重试与竞态。分别检查 API 路由先鉴权及 8 个操作中的相关返回，使用已有监控测试并补足针对性测试。
- [x] 2.3 更新 `frontend/e2e/admin-monitor-notices.spec.ts` 的仪表盘子集，保留公告场景。截取实际角色和数据下 1440px、768px、390px 明暗状态。键盘 Tab 顺序、焦点可见、Enter/Space 激活、Esc 关闭及焦点返回、有文本的状态、数据表替代图表与横向溢出在真实浏览器验收。覆盖 24 桶、真实零、部分错误恢复、陈旧到更新、无权限、Judger 可达而沙箱不可达、未配置探针。记录哪些状态使用 fixture，哪些由隔离 API 提供。

## 3. 设置存储、契约与后台页面

- [x] 3.1 选择后续迁移号，扩展 `db/migrations/`、`db/seed/001_init_rbac_languages.sql` 及实际维护的 `db/DB_init.sql` 兼容入口。用隔离 PostgreSQL 验证新库、已种子库和 baseline 采用路径，预存 false/私有键、其他值、元数据和媒体引用皆保留，首次缺失值按默认，异常同名键有显式升级处置。重复执行受支持的初始化流程不覆盖保存内容。
- [x] 3.2 在 `backend/crates/rhenium-user/src/config/{mod,service,dto}.rs` 落实分组校验、同事务权限复核、revision、冲突错误、已知配置的 schema、审计和 epoch。检查缓存失败不逆转已提交保存，审计或事务失败时业务状态完整回滚。按 PLAN47B4-独审-01 验证只读 GET 成功而 PUT 403，仅写 GET 403 而持经授权提供的当前版本 PUT 成功并仅得 `key` 回执，读写双权可从 GET 取该键版本后 PUT。逐受管键验证缺失或非法版本 400、过期 409，均不披露当前数据，也不产生配置、版本、审计、epoch 或缓存副作用。覆盖同键并发仅一次提交、异键互不覆盖及其他键兼容。切换前盘点旧 PUT 调用，升级 `backend/apps/rhenium-api/tests/live_e2e/journeys.rs:88–108` 及已知工具。需自读的身份仅经显式审批配置双权限，否则暂停其相关写入。切换时验证无版本请求直接拒绝。
- [x] 3.3 在 `rhenium-user` 配置所有者处实现运行期策略读取及两个窄投影，按 `backend/apps/rhenium-api/src/routing.rs` 挂载到公开 auth 和登录后的 system tier。由 `openapi.rs` 与 Utoipa 注解逐项对齐认证、200/400/403/409/503 及业务错误，复用标准响应和 trace。两实例测试冷启动、关闭后立即读、新旧默认、错误不泄漏和 no-store。执行 `make sync-contracts`、审查 OpenAPI 和生成 TypeScript 差异、比较 1.2 的集合，并执行 `make verify-contracts`。从根目录实跑 `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --bin rhenium-api` 和 `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --bin gen_openapi`。内部判题和策略底层数据禁止出现在生成契约。
- [x] 3.4 在 `frontend/src/theme/pages.ts`、`app/routes.ts`、`themes/classic/registry.ts`、`features/admin/access.ts`、`themes/classic/layout/admin/{menu.ts,BreadcrumbNav.vue}` 接入设置入口和分组。新增共享 typed 配置 feature 与 Classic 分组页。浏览器覆盖菜单和深链、无权和仅写拒绝、只读、双权限编辑、保存、冲突、表单错误、重新开启和权限变化。设置页只写管理的字段。冲突保留草稿，经管理 GET 重读且用户确认后才允许再次提交，断言无自动重放，重读失败时草稿仍可恢复。
- [x] 3.5 在现有 `AppTopBar.vue` 与 `HomePage.vue` 接站点元数据及 Banner。测试表单预览、顺序、有效图片 URL 与已存在媒体、空列表/失败回退、键盘切换及公告区继续可用。覆盖上传成功但设置写入冲突与同一 URL 的再次保存。

## 4. 注册与四类准入各自验收

- [x] 4.1 在 `rhenium-user/src/auth/mod.rs` 复用有效注册策略，Classic `features/auth/{api,forms}.ts` 与 `RegisterPage.vue` 按有效状态提示。隔离测试关闭、强制学号含空白规范化、重新开放与账号/角色/统计一致性。浏览器验收关闭文案、学号必填与开放后无自动登录，保护登录和首次改密。
- [x] 4.2 在 `rhenium-user/src/profile/mod.rs`、`upload/{mod,service}.rs` 落实自助资料及头像门禁，保持独立开启效果。验证不能写 nickname/email/profile、文件、头像 URL、缓存或旧头像，管理员按原授权更新他人。Classic `features/portal/profile.ts`、`ProfileSettingsPage.vue` 覆盖两项分别关闭、表单保留、权限先决与重新开启。
- [x] 4.3 在 `rhenium-api/src/routing.rs` 及 `rhenium-submission/src/lib.rs` 的 POST 装配门禁，避免对同路径 GET 生效。使用隔离 PostgreSQL、Redis、RabbitMQ 证明拒绝前无速率、进度、持久化或发布副作用，现有任务仍完成，管理重判仍有原有授权。Classic `features/submissions/`、`ProblemPage.vue` 和 `ContestProblemPage.vue` 走共享表单路径，覆盖在打开页面时关闭、保留代码、重开后手动提交、轮询继续。
- [x] 4.4 在 `rhenium-user/src/issue/service.rs`（当前 530 行）第一次改动即拆分写入/管理与列表/读取投影，保持唯一表写入归属及事务。接入 `issue/mod.rs`、`upload/mod.rs` 及 `features/issues` 所服务的 IssueCreate/IssueDetail。分别测试普通创建、编辑/关闭、回复、图片拒绝、不可见工单原 404、管理员对已有工单的文字编辑、流转、回复与原有删除。验证所有角色的新附件上传均被拒绝，包括管理者和 sysadmin，历史附件仍按原权限读取。复跑工单过滤、草稿与部分上传复用；已经成功上传的既有图片继续可读。

## 5. 集成验证及证据

- [x] 5.1 新建工作仅用合成数据、临时目录、专用 PG 实例、Redis、AMQP vhost 和两份 API 进程。先核对 `backend/apps/rhenium-api/tests/live_e2e.rs:89–140,302–342,393–401`，live fixture 会清理 Redis DB 15，因此必须整实例独占。通过隔离实例设置 `E2E_PG_ADMIN_URL`、`E2E_REDIS_URL`、`E2E_AMQP_BASE_URL`、`E2E_RABBITMQ_MGMT_URL` 及 fixture 账号，再执行 `cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --test live_e2e -- --ignored --test-threads=1`，从隔离实服 `GET /api-docs/openapi.json` 复验其操作集合与生成物一致、达到 1.2 的 93/114 与监控 8。补同一提交双实例、设置并发、三类权限及关闭前已准入的对照。记录实际启动、读写两端及隔离证据。
- [x] 5.2 在 `frontend/` 实跑 `pnpm check`、`pnpm exec tsc --noEmit`、`pnpm test`、`pnpm build`，用 `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e e2e/admin-monitor-notices.spec.ts e2e/admin-system-settings.spec.ts e2e/classic.spec.ts e2e/contests.spec.ts e2e/submissions.spec.ts e2e/issues.spec.ts`，再跑 `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`。至少一次在真实隔离 API 前走管理员保存到普通用户拒绝/恢复；浏览器 route fixture 只证明界面状态。复核 `migrate-frontend-from-react-to-vue/tasks.md:66` 已记录的旧 selector 与固定头部阻挡，以及 `refine-classic-operations/tasks.md:9` 的登录墙 fixture 债务，用本基线重跑分类。若同一用例受影响，不能以债务为由跳过回归。
- [x] 5.3 根目录实跑 `make check`、`make fmt-check`、`make verify-contracts`（也包含于 check）、`pnpm exec openspec validate batch4-redesign-dashboard-and-system-settings --strict`、`make openspec-check`、`git diff --check`。格式化后逐路径 `wc -l` 核对新增及修改的手写文件 ≤500 行，生成物排除。提前把接近上限的 `backend/apps/rhenium-api/src/openapi.rs`（487 行）中的契约断言移到专用测试子模块，如扩展后超限；大测试按资源职责拆分，避免无关重排。审查最终 Git 范围（含未跟踪文件）、生成契约唯一操作数和权限、截图及未覆盖项，报告命令/退出码，生产发布与判题隔离不由这批验收推断。
