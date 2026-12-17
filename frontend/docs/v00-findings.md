# V00 · Vue 迁移基线盘点（完成）

## 决策记录

- 已确认：在 `frontend/` 原地迁移，弃用 React；目标 Vue 3 + TypeScript，PrimeVue 为主要组件库。
- 已确认：Rhenium 在 `/` 提供服务，不兼容旧系统路径与旧书签。
- 已确认：旧 Vue 项目只读参考；允许为了操作和查看体验改进布局与信息呈现。
- 未经确认不改变当前 Rhenium 的业务行为、API 或权限，也不把旧版实现当作规范。

## 旧项目结构观察

参考 checkout：`Distributed-OnlineJudge-Vue-main`，当前环境的绝对路径记录于 [执行手册](README.md)。旧项目有 `admin`、`auth`、`common`、`group`、`homework`、`issue`、`message`、`problem`、`user` 等业务目录；路由分散于多个 route 模块。应用组合入口在 `src/common/utils/router.ts`，布局路由在 `src/common/routes/layoutRoutes.ts`，入口初始化在 `src/main.ts`。

已确认的路由/行为事实：

- 旧 `/` 重定向到 `/home`，并通过 `createWebHistory(getVpnPrefix())` 默认采用 `/app` 前缀（同时识别校园 VPN 路径）。目标站点按用户决定使用 `/`，无需保留此兼容逻辑。
- 主布局聚合首页/公告、用户资料、题目/提交、作业、问题和消息；认证、后台与 404 路由由总 Router 另行组合。
- `homework` 在旧项目承载作业流程；应逐项映射至 Rhenium 竞赛能力，不可只凭名称等同。
- `group` 组件通过旧后台路由可达（`/admin/group(s)...`），但需求基线明确删除班级/用户组；`message` 有独立路由，但私信和邮件已从一期移除。
- 旧项目使用 Vue 3、Vue Router、Pinia 持久化、PrimeVue Aura、Toast/Confirmation 服务、Tailwind 3、Axios、CodeMirror 等。它们只说明旧实现方式，不构成新项目依赖决策；PrimeVue 为用户已选，其他依赖应逐项按实际消费者决定。

## 已枚举的旧路由家族

以下是实际 Router 组合的源码 route modules（不等于最终目标 URL；旧前缀不兼容）：

| 源路由模块                                                            | 观察到的旧路径/功能族                                                                                                         | V00 注意事项                                                                      |
| --------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `src/common/routes/layoutRoutes.ts`、`src/common/views/homeRoutes.ts` | `/`、`/home`、`/notices/:id`、`/forbidden`                                                                                    | `/` 原重定向 `/home`；新站首页使用 `/`。                                          |
| `src/auth/routes/authRoutes.ts`                                       | `/auth`、`/auth/login`、`/auth/password`                                                                                      | 旧 `/auth` 命名不作为新 Rhenium 路由契约。                                        |
| `src/problem/routes/problemRoutes.ts`                                 | `/problems`、`/problem/:pid`、`/statuses`、`/status/:submitId`                                                                | 对照新题目/提交 API 与访问范围。                                                  |
| `src/user/routes/profileRoutes.ts`                                    | `/profile/:id`                                                                                                                | 对照新公开用户资料、个人设置；旧私信入口不自动保留。                              |
| `src/homework/routes/homework.ts`                                     | `/homeworks`、`/homework/:homeworkId` 的 intro/problems/ranking/submit/notifications/clarifications/admin-clarifications 子页 | 逐项与 Rhenium contest 生命周期和协作规格映射，不能只做路径重命名。               |
| `src/issue/routes/IssueRoute.ts`                                      | `/issues`、`/issues/new`、`/issue/:id`                                                                                        | 对照当前反馈契约。                                                                |
| `src/message/routes/messageRoutes.ts`                                 | `/messages`、`/messages/:id`                                                                                                  | 核实需求是否裁剪；缺契约则不得迁移为假功能。                                      |
| `src/admin/routes/adminRoutes.ts`                                     | `/admin` 下 dashboard、perm、problems、homeworks、users、groups、rejudge、notices 等子路由                                    | 逐项核对 Rhenium RBAC，不复制旧 menu/role 决策；groups 和 remote-account 等单列。 |
| `src/common/routes/notFoundRoutes.ts`                                 | `/:pathMatch(.*)*`                                                                                                            | 新站保留 404 体验，不沿用旧框架实现。                                             |

参考 `src/common/utils/router.ts`，总 Router 组合了以上模块；`group` 页面由 `src/admin/routes/adminRoutes.ts` 关联组件，不是单独 Router 模块。其需求裁剪结论来自需求基线，而非“源码无路由”。

## 逐项核对结果

- **旧路由与迁移矩阵：** 十个旧 Router 模块合计 71 条 `path` 声明、62 个唯一旧 path。矩阵包含全部 62 个旧 path，未发现缺行或虚构旧路由；矩阵共 79 条功能行（62 个旧 path + 17 个新增页面/处置项）。旧 `/` 通过布局重定向到 `/home`；目标站在 `/` 显示首页，不保留 `/app` 或 VPN history base。
- **目标路由：** `route-map.md` 有 58 个唯一 PageId；矩阵 60 个目标项中多出的 `待补`、`裁剪` 是状态而非 PageId。两份文档中的 58 个真实页面 ID 完全一致。页面清单中的访问条件是入口概览；API 操作的精确权限、资源归属、比赛时段仍由后端执行。
- **主要功能归属：** 旧认证→V02；门户/用户→V03；题库→V04；提交/判题→V05；作业流程按实际业务映射竞赛参与 V06、竞赛管理 V08；反馈→V07；用户/题目/竞赛/系统管理归 V08。旧 FPS 整题导入已确认裁剪。群组、私信、远程判题等按需求基线裁剪；旧 `/admin/config`、`/admin/classes` 是菜单分组/未挂载入口，不按可达页面迁移。旧顶栏登出调用的 API 已废弃，矩阵已映射到当前 A57。
- **API 覆盖：** `api-coverage.md` 对当前 OpenAPI 的 89 条 path、110 个 method+path 行逐一匹配；没有缺失或多余操作，110 个 `operationId` 全部一致且唯一，110 个 Rust 源码链接/行号有效。矩阵引用的 A 编号均有定义；`A34–A39` 作为区间明确涵盖测试点列表/新增、ZIP、预览/更新/删除、导出、下载和替换，此外补记 A57 登出。
- **挂载与权限：** 核对 `rhenium-api::build_router` 的 public、optional-auth、authenticated、authenticated-upload、testcase-upload、admin-monitor tiers，以及业务 crate 的 router composition。`make verify-contracts` 以当前后端导出的 OpenAPI 对照契约成功。API 表的“路由层级”不承诺具体角色；管理操作的权限、所有者/协作者边界和异常处理依据 handler/service 及对应 RBAC/OpenSpec。
- **跨层约束：** 问题反馈的所有者/可见性/状态、竞赛 access_mode/开始结束阶段/协作角色、提交代码与测试点字段可见性、测试点文件安全、用户管理与 RBAC、监控读写权限，均保留各自规格为事实来源；矩阵未把前端菜单权限当成服务端授权。

## 用户确认的范围结论（2026-12-17）

1. **旧账号迁移：不做。** 不迁移旧系统账号、密码或 SSO 身份；登录仅按 Rhenium 当前契约实现。
2. **FPS 整题导入：裁剪。** 不实现旧 `ProblemImport.vue` 的本地 FPS 整题导入；现有测试点 ZIP 上传仅用于测试点，不扩展成题目导入。
3. **第二主题和账户偏好：本轮不做。** 只交付 classic；保留未来可扩展的模块边界，但不实现第二主题、主题切换/预览、账户偏好同步或其 API。

范围选择已关闭。没有发现已支持页面必须先改变现有 Rhenium API/数据库契约才能开始 Vue 迁移的阻塞项。
