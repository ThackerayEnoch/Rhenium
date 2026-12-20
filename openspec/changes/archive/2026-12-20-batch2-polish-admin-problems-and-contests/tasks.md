# Tasks

Owner 已通过 `e893` 批准 A–D 口径，并已同步到设计、delta 和本清单。GPT6.3 复核方案修订后，按另行派单实施。各块各自交付回归。Block 4 使用 Block 1 已拆出的前端边界，可独立于 Block 3 发布。

**PLAN47B2-独审-01。** 开始每块前记录该块基线、候选文件及行数。该块完成时按仓库工具格式化实际改动，逐项对照该块起点的差异，记录每个修改、移动后保留及新增的手写源码与测试文件的相对路径和 `wc -l` 结果。每份文件须 ≤500 行，包括 Rust、Vue、TypeScript 和测试夹具。发现超限须在该块按职责拆分并重跑对应回归和行数检查。生成契约按既有只读比对验证；新增测试放在独立测试文件，既有套件仅调整受本批影响的断言或接入独立模块。

## 1. 后台题库分页与元数据（#8–9）

- [x] 1.1 修改 `backend/crates/rhenium-problem/src/problem/{catalog,dto,mod}.rs` 和 `backend/apps/rhenium-api/src/openapi.rs`，在两个端点分别于分页前和返回前排序。后台新增只读审计投影，`updated_by` 显示最后核心配置编辑者、`updated_at` 显示题目行更新时间。覆盖用例维护仅推进时间、缺失昵称／审计引用、公共详情／列表和写响应字段兼容。隔离数据库夹具验证跨页、越界、空筛选、交错展示 ID、隐藏、创建者／模式／标签／关键词组合的 total、各 ID 用户进度与判决，以及查询无 N+1。
- [x] 1.2 更新 `backend/apps/rhenium-api/tests/polish_classic_block1/projections.rs:189–224` 的既有排序预期并保留逐 ID 状态断言。新建同测试目标下独立 `admin_problem_catalog.rs` 模块，用现有一次性夹具验收匿名 401、无后台权限 403、后台字段与公共／写入响应隔离及生成 OpenAPI 安全声明。保留并运行现有 2321 行 `src/router_tests.rs` 和既有 problem crate 路由测试。执行 `make sync-contracts`、审阅两份生成物、执行 `make verify-contracts`。
- [x] 1.3 **首次修改 `frontend/src/features/admin/contests.ts`（541 行）时在本块拆分。** 将 `useAdminContestProblemSearch` 移入 `contestProblemSearch.ts`，接 `problemApi.ts` 的新生成类型，保持角色分支、筛选和分页。将 `useAdminContestForm` 原样移到 `contestForm.ts`，使创建／编辑草稿和保存逻辑不与题库查询或列表、统计共处。原文件保留列表和统计查询，本块暂时重导出两者供现有 `ContestForm.vue` 调用，Block 3 切换直接导入时移除重导出。本块复跑现有比赛创建／编辑／选题回归，独立 `contestProblemSearch.test.ts` 检查公开／后台请求、关键词和标签及仅自己筛选时回到首页、翻页保持筛选。此阶段的 663 行 `ContestForm.vue` 保持基线文件字节。
- [x] 1.4 在 `frontend/src/features/admin/{problemApi,problems}.ts` 与 `frontend/src/themes/classic/pages/admin/problem/ProblemList.vue` 接四列、字段说明与蓝色链接。新增独立 `frontend/e2e/admin-problem-catalog.spec.ts` 覆盖分页、缺失昵称／旧 DTO、正常时间、鼠标键盘导航。复跑现有 `admin-problems.spec.ts` 和 `ProblemsPage.test.ts`，核对原过滤、标签和判决条。
- [x] 1.5 本块结束记录上述文件和新增测试逐文件行数。额外核对基线 `problem/catalog.rs` 408 行、`openapi.rs` 460 行、`projections.rs` 303 行。若查询或投影推过上限，在同块把后台列表投影提为 problem 模块内文件，保持公共查询与端点不变；若 OpenAPI 文件超限，在本块把现有内嵌文档测试移入同级专用测试模块，并同时验证 API 与 OpenAPI 生成目标。592 行 `src/main.rs` 继续沿现有挂载路径，超过 500 行的 `router_tests.rs` 与 `rhenium-problem/tests/problem_core.rs` 仅运行作回归。

## 2. 题目高级设置（#10）

- [x] 2.1 调整共享 `frontend/src/themes/classic/pages/admin/problem/{ProblemEdit,ProblemJudgeSettings}.vue` 与 `frontend/src/features/admin/problemEditor.ts`。将栈、代码分享和判题设置组合进专用折叠区；基线 `ProblemEdit.vue` 为 490 行，把高级区内部布局与控件提为 `ProblemAdvancedSettings.vue`，共用同一 draft。在新独立 `frontend/e2e/admin-problem-advanced.spec.ts` 验收关闭时提交相同字段、折叠保留草稿、回填和隐藏错误定位，现有批量 testcase 用例验证原权限和路径。
- [x] 2.2 更新 `ProblemJudgeSettings.test.ts`、`problemEditor.test.ts` 与既有 E2E 的受影响断言，保留编译反馈只命中当前 checker 草稿、忽略旧响应、无编译权限作者仍按原流程保存。复核无契约差异，记录本块每份改动的手写源码和测试文件行数。

## 3. 比赛用词、选题与保存（#12–16）

- [x] 3.1 更新 `frontend/src/themes/classic/layout/admin/{menu.ts,BreadcrumbNav.vue}` 与 `frontend/src/themes/classic/pages/admin/contest/ContestList.vue` 的用户可见文案，接现成昵称和用户名／空值兜底。对 `frontend/e2e/admin-contests.spec.ts` 的菜单、面包屑和创建人断言做最小更新。复跑导航、访问权限、范围／搜索／分页及可见性失败恢复。
- [x] 3.2 **同块拆分首次修改的 `ContestForm.vue`（663 行）。** 父表单保留路由、载入／回填、权限、比赛字段、高级区、表单保存和近保存反馈，直接调用 `contestForm.ts`。提取 `ContestLineupDialog.vue` 管理已选题列表、显隐、题号／标题搜索、限制控件、删除及题单验证反馈；再由该组件打开 `ContestProblemPicker.vue`，后者管理目录搜索、标签、仅自己、翻页、错误重试和跨页临时选择，直接调用 Block 1 的 `contestProblemSearch.ts`。把题单草稿、题号与限额、标题查询及题单验证移入 `contestLineup.ts` 的题单 composable，由 `contestForm.ts` 调用并纳入回填与最终保存。外层子组件通过类型化状态和操作访问同一份题单。内层以当前题单预选，确认时提交按题目 ID 去重、保留标题的选择列表，取消时不改草稿。移除 `contests.ts` 对两函数的临时重导出。两弹窗去难度并调整列宽。
- [x] 3.3 用独立 `frontend/e2e/admin-contest-lineup.spec.ts` 验收首开与多次打开的已选集合、换标签或关键词后翻页、跨页选择、明确取消某题、未确认关闭、保留既有题的相对顺序和限额、新题追加、空限额继承，以及桌面／窄屏的标题与数字控件。另验证公开／特权查询分支和编辑、复制的服务端题单回填。
- [x] 3.4 在 `contestForm.ts` 与父表单落实新建初值、隐藏管理人员／协助用户高级折叠、失败反馈与定位。独立 `frontend/e2e/admin-contest-save.spec.ts` 覆盖默认有效的单次 POST 与确认后返回、编辑和复制回填、合法编辑请求、编辑保留口令／复制需新口令、400／403／网络未确认保留草稿、收起时保留高级值、错误展开、名单重试和核心部分成功反馈。缺标题／语言／赛题、无效日期或反向区间、无效序号／限额／保护赛口令均可定位且零写入。用固定时间覆盖跨日及 DST 的两个实际小时。复跑原管理用例，核对角色边界及生成契约无变化。
- [x] 3.5 记录本块逐文件格式化行数，包含父表单、两个弹窗、从 Block 1 接手的表单与查询、相关测试。现有 `admin-contests.spec.ts` 基线 384 行，新用例按题单与保存职责进入上述单独文件。题单提取后继续核对 `contestForm.ts` 的新增校验与保存代码行数，确保同一入口处理写入和回填。

## 4. 比赛统计（#17）

- [x] 4.1 在 `frontend/src/themes/classic/pages/admin/contest/ContestStatistics.vue` 用既有 API 字段接 MLE／其他、总数、tooltip 和等价文本。独立 `frontend/e2e/admin-contest-statistics.spec.ts` 覆盖非零 MLE、其他、零计数、`display_seq`、标题、七段堆叠总数、四卡和零分母。既有 `admin-contests.spec.ts` 的旧响应示例继续验证趋势及明细缺字段时的回退。
- [x] 4.2 在 `backend/crates/rhenium-contest/src/rank/{service,mod,dto}.rs` 用同一快照生成汇总／逐题／趋势，按完整 UTC 赛程分至多 20 桶。将新增统计查询放在 rank 模块的 `statistics.rs`，现有排行榜查询保留在 `service.rs`。在独立数据库测试模块验证首末点、内部边界、进行中未来空桶、空赛、极短和长赛、UTC／DST、非法历史赛程、题单变化和悬空关联、练习／他赛隔离、判决当前状态及重判不增行数。验证同一响应的逐题、趋势和总提交对账并检查大合成夹具的查询计划与上限。
- [x] 4.3 实施单独的学生分页读取，身份只含站内 ID、username 和 nickname。使用独立路由和数据库测试模块分别验证实际挂载、OpenAPI 与角色矩阵，复用现有测试目标。现有 `main.rs`（592 行）、`router_tests.rs`（2321 行）和 `rhenium-contest/tests/contest_core.rs`（542 行）均走原挂载／回归路径。矩阵覆盖匿名、普通参赛者、create-only、异场管理员、纯 Viewer、该场 Collaborator、所有者且有更新权限、全局管理及超管，以及授权撤销后的直接请求。验收 no-store、无多余身份字段、零尝试名册、非名册提交者、缺账号、重复 AC、AC 后提交及管理员行按相同条件入表，确认正式榜与 Excel 排除不变。
- [x] 4.4 更新 `frontend/src/features/admin/contestApi.ts`，从 Block 1 已拆短的 `contests.ts` 将 `useAdminContestStatistics` 提到 `contestStatistics.ts`，接汇总趋势及按能力独立取页的明细查询。统计页消费其响应，比赛列表继续在 `contests.ts`。独立统计 E2E 覆盖加载、空数据、旧后端、管理员与纯 Viewer、403／重试、切换比赛／页丢弃过期响应。执行 `make sync-contracts`、审核 OpenAPI 与 TS 契约和路由安全声明、执行 `make verify-contracts`。
- [x] 4.5 在 `backend/apps/rhenium-api/src/openapi.rs` 登记新增权限受限读操作，调整既有文档计数断言。复核 Block 1 后的 OpenAPI 文件行数，如新增登记造成超限，在本块将既有内嵌测试移至专用 sibling 模块，验证 API 二进制和生成器都能运行原测试。新增路由和统计用例放在独立文件，避免向两份既有大路由测试源追加。分别登记 `rank` 查询、统计前端和所有直接修改的手写源码、测试及挂载模块行数，确保格式化后均符合上限。

## 5. 集成验证

- [x] 5.1 在实施完成后运行以下检查，记录服务版本、命令退出码、基线对照、环境阻断及未验收项。对照四块 delta、生成物和最终差异，核对各块已登记格式化后的逐文件行数。

从仓库根执行：

```sh
make fmt-check
cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --bin rhenium-api router_tests
cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --bin rhenium-api openapi::tests
cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --bin gen_openapi openapi::tests
cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-problem -p rhenium-contest
cargo test --manifest-path backend/Cargo.toml --locked -p rhenium-api --test polish_classic_block1 -- --ignored
make check
make openspec-check
pnpm exec openspec validate batch2-polish-admin-problems-and-contests --strict
git diff --check
git status --short --branch
```

运行忽略的数据库集成测试前，按 `backend/apps/rhenium-api/tests/polish_classic_block1.rs:14–15` 提供一次性隔离空白 PostgreSQL、Redis、AMQP。将新增的统计夹具接入实际隔离数据库测试目标，记录该命令并分别报告，缺服务时记为未验证。

在 `frontend/` 执行：

```sh
pnpm run check
pnpm run test src/features/admin/contestProblemSearch.test.ts src/features/admin/problemEditor.test.ts src/themes/classic/pages/admin/problem/ProblemJudgeSettings.test.ts src/themes/classic/pages/problems/ProblemsPage.test.ts src/themes/classic/pages/contests/RankingComponent.test.ts
pnpm run build
PLAYWRIGHT_CHANNEL=chrome pnpm run test:e2e e2e/admin-problems.spec.ts e2e/admin-problem-catalog.spec.ts e2e/admin-problem-advanced.spec.ts e2e/admin-contests.spec.ts e2e/admin-contest-lineup.spec.ts e2e/admin-contest-save.spec.ts e2e/admin-contest-statistics.spec.ts
```

保留 Batch 1 已记录的两条 `App.test.ts:128,152` 登录墙重定向失败及 `frontend/e2e/classic.spec.ts` 匿名债务，实施时以已知基线重跑确认。针对局部失败报告命令与实际覆盖。审核新旧主题、窄屏、键盘与角色差异，浏览器与隔离数据库结果分别列示。

## Workflow follow-up

- 负责人依据确认后的最终行为同步主规格，并与活动 V08B／V08C Change 的相关段落去重或标记取代，避免归档覆盖新行为。
- 按仓库门禁另行审核归档。
