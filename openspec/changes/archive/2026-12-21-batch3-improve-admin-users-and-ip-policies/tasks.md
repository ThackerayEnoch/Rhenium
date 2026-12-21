# Tasks

## 1. 评审与实施入口

- [x] 1.1 将已纳入 Owner 裁决与两项审计处置的第 2 轮方案沿 `msg_bbf6452aa83a` 提交 PLAN_REVIEW，复审并另派实施。核对本批服务端首改保护、受限配置、敏感随机 Excel 和 V08A 先合流的要求。以复审记录和目标 Change strict 验收。

## 2. A · #19 管理列表

- [x] 2.1 首次触碰 `frontend/src/themes/classic/pages/admin/user/UserList.vue`（567 行）时，将现有创建对话框及其表单展示移到同目录 `UserCreateDialog.vue`，保留 `features/admin/users.ts` 的共享状态、调用与权限；独立 `UserListRowDetails.vue` 提供资料、角色和完整字段。原页保留搜索、表格、分页及编辑入口。逐文件 `wc -l` 核验 ≤500，并用 existing create/update/reset/roles 夹具核验拆分前后请求和交互等价。
- [x] 2.2 使用现有 `AdminUserDto` 填满列表/详情字段，保持角色分级。用 `e2e/admin-users.spec.ts` 的合成账号矩阵验收独立读权限、完整字段、空值、字面长文本和分页；树立加载、空、错误三类状态，验证 320/375/桌面、200% 缩放、Tab/Enter/Escape、焦点还原及非颜色状态。确认无生成契约差异。

## 3. B · #20–22 批量创建和预览

- [x] 3.1 扩展 `backend/crates/rhenium-user/src/admin/{dto.rs,mod.rs,import.rs,service.rs}` 的模式、条件字段和随机值独立校验。将现有 `service.rs:170–348` 的批量编排移到 `admin/batch.rs`，单人 CRUD 保留在原 service（474 行基线）。复用账号写入错误映射、当前哈希与导入事务。用合成输入验收旧请求兼容、浏览器随机格式独立校验、固定值配置缺失或不合规、授权和英文句号要求，以及首次改密选项优先级。测试中仅使用合成占位。
- [x] 3.2 使用专用一次性 PostgreSQL 搭建新黑盒 `rhenium-user/tests/admin_bulk.rs`。覆盖 1/500/501 行、用户名规范化、邮箱学号重复、并发重叠、权限撤回、默认角色异常、整体回滚、角色/统计/审计/epoch 一致，核验失去响应后提交的重复请求不创建或覆盖。以 `cargo test --manifest-path backend/Cargo.toml -p rhenium-user --test admin_bulk --locked` 验收。
- [x] 3.3 在 `frontend/src/features/admin/userImport.ts` 和 `frontend/src/themes/classic/pages/admin/user/{UserImport,UserGenerate}.vue` 接入共用模式、日期与预览。提交确认后在浏览器逐人安全生成。验证格式、缺随机源、固定请求无明文、合成首表第 6 行、B–D 列、工作簿阈值和无密码预览。冻结时钟按 `Asia/Shanghai`、`UTC` 和带 DST 的 IANA zone 测日历、跳时、重叠和 UTC 请求；覆盖首次改密默认和允许关闭的分支。由前端日期、随机规则单测和 e2e 验收。
- [x] 3.4 在 `db/migrations/` 的下一有序编号加入账号标记。于 `backend/apps/rhenium-api/src/` 新建专用配置加载模块，仅从 API 进程受限环境取固定值，使用 `rhenium-user` 的模式校验、脱敏和禁用状态，向 import 注入。首次涉入 `main.rs`（592 行）时，将 `build_router`、`RouteTiers`、tier assembly、body-limit helper（现约 154–362 行）移到 `src/routing.rs`，main 保留启动和依赖注入，维持路由测试入口；逐文件验收 ≤500。以隔离数据库验证旧行缺省、固定行创建原子性、配置不可用失败及旧方法可用。专用配置模块使用合成配置测试。
- [x] 3.5 在 `rhenium-infra/src/authz_read/{mod,queries}.rs` 和 `rhenium-auth/src/authz/context.rs` 传递权威标记，在 `rhenium-auth/src/middleware.rs` 统一判断认证与可选认证，并在 `rhenium-user/src/{auth,profile}/` 处理登录标志及首改事务。 `profile/mod.rs` 当前 484 行，先把 `change_password`、`first_password`、替换密码事务和专用错误移入 `profile/password.rs`，通过原入口重导出。生产权威查询路线复用已有 `session.rs`；若实施确需触碰该 864 行文件，同批把撤销、清理、登出移至 `session/revocation.rs`，在线会话及 TTL 更新移至 `session/online.rs`，原模块保留类型、签发和认证续期，各 ≤500。验收固定账号 Cookie/Bearer 的最小允许集合、413 等全局治理与有效受限请求的结构化拒绝、跨节点先前 token 失效、重复首改与旧未初始化账号行为。
- [x] 3.6 `frontend/src/{app/routes.ts,features/auth/session.ts,features/auth/forms.ts,api/errors.ts}` 和现有 `ChangePasswordPage.vue` 支持受限态、页刷新/深链接探测、失败、取消和新值重登，保留既有账号保 TTL 的首改行为。用隔离 e2e 或合成会话验证受限态禁止业务导航，且无循环保留或假放行。

## 4. C · #20–22 结果生命周期

- [x] 4.1 在 `admin/batch.rs` 的事务内收齐返回元数据，现有 import handler 返回 no-store。确认三种新模式均无凭据回显、旧模式保留成功响应字段、结果用户名与提交规范化身份匹配。故障注入检查回滚、提交后响应丢失及安全日志，并核验无重取明文的路由。
- [x] 4.2 两入口复用 `features/admin/userImport.ts` 及 classic 独立结果组件。以 Playwright 文件和剪贴板断言检查二次确认并复核授权前的禁用、随机 Excel 仅关联的成功行、普通 Excel/JSON 无凭据和公式文本输出。测试合成成功回包乱序和身份/计数不匹配、失权、失败、超时、未知无自动重试、迟到回包、五分钟、下载后/切页清理。只授 `user:create` 的经办人以本人资料复核权限，核查不得调用管理员用户列表。

## 5. D · #23 登录 IP 策略

- [x] 5.1 在 `backend/crates/rhenium-user/src/security/{dto.rs,mod.rs,service.rs}` 实现严格分页、精简投影和 status，列表 SQL 放入 `security/ip_strategy_list.rs`，保留现有 security service（394 行基线）的写入与批量职责。通过 `rhenium-api/src/router_tests/user.rs` 与 `rhenium-api/src/openapi.rs` 验证新 GET 路由、拒绝匿名和仅有 manage 的调用、固定顺序、参数报错及既有路径优先级。沿用 `rhenium-user/src/lib.rs` 的 admin/security 合并入口。
- [x] 5.2 在现有 PUT 支持精确版本检查，使用 `backend/crates/rhenium-core/src/error.rs` 的业务码体系加入 409。由表归属模块保留事务写入，复用 `ip_policy.rs` CIDR 校验，统一单查和 `auth/mod.rs:290–323` 登录读取的同快照查询。新增 `rhenium-user/tests/ip_strategy_management.rs` 覆盖空库、页外总数、筛选排序、裸 IP/错误 host bits/去重/200 上限、备注、保留式禁用/重置、预览及应用权限、事务冲突和并发完整读。隔离场景验证两族、scope、缺失客户端 IP、到期等值、提交前后跨实例读取及既有会话行为；复用 `http_tests.rs` 合成来源测试。
- [x] 5.3 在 `frontend/src/features/admin/{api,ip}.ts` 使用生成契约接入分页和版本字段。在 `UserIPWhitelist.vue`（588 行）首次触碰时，将已有编辑对话框与规则详情分别移到同目录 `UserIpStrategyEditor.vue` 和 `UserIpStrategyDetail.vue`，原页保留选人、筛选、列表、路由分支；若需要编辑共享批量页 `UserIPImportBatch.vue`（533 行），同一次将批量预览表与确认区域移到 `UserIpBatchPreview.vue`，原页保留输入和提交编排。保持原样式作用域与业务权限，逐文件 `wc -l` ≤500。用独立 read-only、manage-only、read+manage、具备/不具备 `user:view:all` 的合成会话验收无越权请求、状态提示、表格分页、规范化详情、重置/禁用确认和冲突后的重读。
- [x] 5.4 **PLAN47B3-独审-01 P1**。在 PUT DTO 增加 `create_only` 与互斥校验，在用户行锁及授权复查之后且写入之前检查策略是否存在。隔离 PostgreSQL 以两个独立 API 连接同步尝试首次创建，验收一个成功、一个 409，仅保留获胜策略、CIDR 和成功审计；覆盖旧无条件 upsert 的新建、更新及与批量写入共享锁的语义。classic 的无记录详情走仅新建，冲突刷新后要求重新确认。

## 6. 契约及联验

- [x] 6.1 B、C、D 每次影响 HTTP DTO、路由、响应头或错误码时，改相应 utoipa 注解（query 参数、返回 DTO、业务状态和 Cookie/Bearer），在仓库根执行 `make sync-contracts` 并审查 `contracts/openapi.json`、`frontend/src/api/generated/schema.d.ts` 及已有非 HTTP `ErrorCode` 绑定的必要差异；执行 `make verify-contracts`。前端不手写重复契约。
- [x] 6.2 在无真实账号或凭据的隔离环境运行 `cargo test --manifest-path backend/Cargo.toml -p rhenium-user --test user_core --locked`、`cargo test --manifest-path backend/Cargo.toml -p rhenium-user --test ip_strategy_management --locked`、`cargo test --manifest-path backend/Cargo.toml -p rhenium-api router_tests::user --locked` 和 `cargo test --manifest-path backend/Cargo.toml -p rhenium-api http_tests --locked`。数据库类测试只传本次一次性数据库地址，缓存/会话类用一次性 Redis，涉及完整 API 挂载时使用隔离 MQ。全程用合成账号、IP、工作簿和默认模式占位内容。
- [x] 6.3 运行 `pnpm -C frontend check`、`pnpm -C frontend exec tsc --noEmit`、`pnpm -C frontend test`、`pnpm -C frontend build`、`(cd frontend && pnpm exec playwright test e2e/admin-users*.spec.ts)`。若合成用例新增后将超过 500 行，按用户列表/权限、批量创建/结果、IP 策略三个测试文件拆分并保留既有夹具。用同一合成数据记录旧站规则与 classic 的桌面和窄屏对照，核实迁移 Change 记录的旧选择器与固定头部阻塞问题是否影响本批，并分别报告基线债务与回归。
- [x] 6.4 执行 `make check`、`make fmt-check`、`pnpm exec openspec validate batch3-improve-admin-users-and-ip-policies --strict`、`make openspec-check`、`git diff --check` 和差异范围审阅。保留未执行、失败及环境受限结果，隔离验证与发布验收分别记录。
- [x] 6.5 **PLAN47B3-独审-02 P2**。用现有契约的路径与 HTTP 方法实测基线 90/111，并核对新增 GET 的路径差集和实际结果（当前范围预计 91/112）。更新 `backend/apps/rhenium-api/{src/router_tests/contest.rs,tests/live_e2e/support.rs,src/openapi.rs}` 的固定断言。保留竞赛分类计数，断言无多余路径/操作、operationId 唯一、GET 精确 Cookie/Bearer 和现有 IP PUT 契约。 `openapi.rs` 当前 466 行，若变更达到 500 行上限，将校验测试从同文件抽到 `src/openapi_tests.rs`，保留两个编译目标的模块路径。若 `tests/live_e2e.rs`（452 行）接近上限，将新增账号/策略旅程放 `tests/live_e2e/admin_batch.rs`，主文件留 fixture 启动和回收。
- [x] 6.6 双目标和权限验收。运行 `cargo test --manifest-path backend/Cargo.toml -p rhenium-api openapi::tests --locked`、`cargo test --manifest-path backend/Cargo.toml -p rhenium-api router_tests::contest --locked`。用 `cargo run --manifest-path backend/Cargo.toml -p rhenium-api --bin gen_openapi --locked -- --out <隔离目录>/openapi.json` 获取编译目标文档，与认证后运行端点 `GET /api-docs/openapi.json` 及生成契约逐组对照。为合成 fixture 注入一次性 PostgreSQL、Redis、RabbitMQ 并运行 `cargo test --manifest-path backend/Cargo.toml -p rhenium-api --test live_e2e --locked -- --ignored --test-threads=1`，覆盖匿名 OpenAPI 401、IP 列表独立权限、创建前置和受限首改仅许可请求。记录两个目标的实际路径/操作计数、错误返回、认证边界和隔离环境状态。

## Workflow follow-up

- 实施与全量验证后，先确保 V08A 已同步到主规格，再核对和同步本 Change 的 delta。归档沿授权流程进行。
