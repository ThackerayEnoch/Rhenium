# V00 · Classic 源码直迁基线

## 决策记录

- 已确认：在 `frontend/` 原地迁移，弃用 React；目标 Vue 3 + TypeScript，PrimeVue 为主要组件库。
- 已确认：Rhenium 在 `/` 提供服务，不兼容旧系统路径与旧书签。
- 已确认：直接迁入旧版实际挂载的 Vue 视图、展示依赖、样式和资源。恢复旧 DOM 层级、组件、插槽、class、样式顺序、资源、断点和交互，仅调整文件归类、导入路径、路由目标、数据绑定和事件接线。
- 已确认：Rhenium 继续提供数据、操作、路由、会话和权限。先完成主导航、认证导航及共享壳层的新旧对照，再逐页恢复 V01–V04 当前已注册的 12 页。V05–V09 仅保留原有计划。
- 视觉或交互取舍逐项确认。源文件、位置、原因及影响见下表。已明确批准的例外继续有效，包括缺少合适站点欢迎图时保留旧区域的尺寸、位置和空白。

## 导航与壳层迁移清单

以下旧路径相对旧 checkout，目标路径相对 `frontend/src/themes/classic/`。

| 旧版文件及实际依赖                                                                                | 目标位置                                                      | 必要业务接线                                                                                                                                                                                                                      |
| ------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `src/common/views/layout/AppLayout.vue`、`layout.ts`，由 `src/common/routes/layoutRoutes.ts` 挂载 | `layout/AppLayout.vue`、`layout/layout.ts`                    | 将 `RouterView name="main"` 接到 Rhenium 当前页面出口。保留 wrapper、主内容容器、遮罩和原类名。复用应用的错误捕获、加载回退和会话状态。                                                                                           |
| `src/common/views/layout/AppTopBar.vue`、PrimeVue MegaMenu 与 StyleClass                          | `layout/AppTopBar.vue`                                        | 保留 `start`、`item`、`end` 插槽，品牌、主菜单、右侧操作和移动端菜单结构。首页接 `/`，题目接 `/problems`，列表和详情保持同一菜单高亮。本人主页接 `/users/:userId`。登出、进行中与重试复用 `features/auth`，路由沿用当前应用行为。 |
| `src/auth/views/AuthIndex.vue`、`src/auth/components/AuthTopBar.vue`                              | `layout/AuthIndex.vue`、`layout/AuthTopBar.vue`               | 认证页沿用独立壳层，品牌链接接 `/`，主导航与认证导航共享本地明暗状态。                                                                                                                                                            |
| `src/common/assets/styles.scss`、`tailwind.css`、`layout/layout.scss` 及其全部 partials           | `styles/styles.scss`、`styles/tailwind.css`、`styles/layout/` | 旧 `src/main.ts` 依次加载 SCSS（含 PrimeIcons）、Tailwind、Font Awesome。按旧顺序接入现有启动入口，保留 SCSS 选择器和 Tailwind utility。旧 `tailwind.config.js` 的断点、扫描范围与插件设置已与目标配置对应。                      |
| `src/common/assets/ujn.svg`、`src/locales/zh-cn.ts`、旧 Aura 与 `.app-dark`                       | `assets/ujn.svg`、`locales/zh-cn.ts`、现有 PrimeVue 初始化    | 已有 `assets/ujn.svg` 与旧资源逐字节一致。组件文案与主题接到 `app/createApp.ts`，沿用根节点 `.app-dark`。品牌文字和版本标记见下表。                                                                                               |
| `src/App.vue` 的两组 Toast 与 NProgress，`src/main.ts` 的 Toast/Tooltip 初始化                    | Toast 等展示接入 classic 壳层，路由进度接入现有 `app/`        | 保留原展示位置及进度行为，应用仍复用唯一 Router、自身错误映射和认证守卫。                                                                                                                                                         |
| `src/common/views/layout/AppConfigurator.vue`、`src/message/components/TopBarMessage.vue`         | 按已确认的桌面留白与移动端可用项处理                          | 外观面板包含预设/调色能力，消息面板绑定私信契约。两者均是旧右侧操作区的实际依赖，影响桌面和移动布局。                                                                                                                             |

旧 lock 中 PrimeVue 和 Aura 源包均为 4.3.3、TailwindCSS 为 3.4.17。目标锁定 PrimeVue 4.5.5、`@primeuix/themes` 1.2.5 和 TailwindCSS 3.4.19，当前 manifest 缺少 Sass、PrimeIcons、Font Awesome 和 NProgress。先用实际 DOM、样式及操作核对运行依赖的表现，再按差异定位是否需要调整版本。旧顶栏源码存在 `text-[var(--primary-color)] ]`，`v-styleclass` 在两套顶栏都被使用，旧入口没有显式注册该指令。高亮、指令是否实际生效及键盘行为留待旧版运行核对，任何可观察修正需列差异。

## 导航与全局壳层差异

### 用户已确认

- 评测、比赛、反馈、管理、消息和调色盘涉及的桌面区域保留原尺寸并留白，移动端只收纳可用菜单项和操作。空白区域保留原几何位置，不加入假链接、空操作按钮或键盘焦点。保留原 MegaMenu 移动端菜单结构。
- 旧校标和品牌容器沿用，两套顶栏显示 Rhenium，主顶栏原版本标记位置留白。首页页脚文字在首页阶段核对。
- 复用旧用户弹层。游客在弹层中进入登录或注册；登录后从弹层进入个人主页、个人资料、账户安全或执行登出。
- 排行榜在桌面和移动端均接在「题目」之后。共用壳层沿用旧页脚范围，首页页脚留在首页批次。
- 会话未确认和登出撤销未确认使用旧版同款右上角 PrimeVue Toast，保留 Rhenium 的常驻状态和重试行。
- 已确认补齐两处旧键盘行为，方向键选中 MegaMenu 项可用 Enter 激活，用户弹层可用 Escape 关闭并将焦点返回触发按钮。

### 来源与布局影响

| 旧文件及位置                                                           | 与当前能力的冲突                                                                                                                                 | 可观察影响                                                                                       |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------ |
| `AppTopBar.vue:39–62,158–175` 的评测、比赛、反馈、管理                 | 根应用当前只注册 V01–V04。四个目标页面分别归 V05、V06、V07、V08。管理还依赖当前权限。                                                            | 桌面保留四个菜单项所占位置及尺寸，移动菜单只显示可访问项。                                       |
| `AppTopBar.vue:193–202` 与 `TopBarMessage.vue`                         | 私信/未读消息契约已裁剪；窄屏省略号的 `@next` 指向消息菜单容器。                                                                                 | 原铃铛区域桌面留白，移动端省略号对应的消息操作按已确认范围裁剪。                                 |
| `AppTopBar.vue:183–190`、`AuthTopBar.vue:28–35`、`AppConfigurator.vue` | 旧面板还能选择预设及调色，范围限本地明暗开关。                                                                                                   | 桌面保留调色盘所占位置，窄屏只保留可用的外观操作。                                               |
| `AppTopBar.vue:148–153`、`AuthTopBar.vue:17–21`、`Index.vue:33–49`     | 旧壳写死 UJNOJ 与 `v1.1.4`。                                                                                                                     | 两套顶栏显示 Rhenium，保留校标、容器和原版本位置。首页页脚文字待确认。                           |
| `AppTopBar.vue:205–229` 与 `AppLayout.vue:22–31`                       | 旧账户菜单只有个人主页和登出。Rhenium 另有访客入口、本人资料、账户安全、会话未确认及撤销重试。旧壳也没有当前顶栏的全站排行榜入口和通用站点页脚。 | 已确认复用原用户弹层和右上角 Toast，排行接入 MegaMenu，页脚沿用旧壳范围。见 [V01 对照](v01.md)。 |
| `AppTopBar.vue:90–101`                                                 | 旧 `survive()` 定时续会与 Rhenium 现有会话恢复机制不同。                                                                                         | 续会交由当前会话层。验收检查匿名、已登录和会话未确认时的导航与提示。                             |

## V01–V04 页面来源与业务接线

目标文件相对 `frontend/src/themes/classic/`。当前目标文件路径用于定位替换点。

各批的确认、实际迁入与对照结果见 [V02 直迁记录](v02.md#旧视图直迁)、[V03 直迁记录](v03.md)及 [V04 直迁记录](v04.md)。

| 当前路由               | 旧版实际来源                                                                                            | 目标文件                                                        | 业务接线与须追踪差异                                                                                                                                                                                                                                                            |
| ---------------------- | ------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `/login`               | `src/auth/views/SignIn.vue`                                                                             | `pages/auth/LoginPage.vue`                                      | 复用认证登录、错误映射、安全回跳及首次改密。旧卡片第 31–46 行有旧系统登录按钮和公告弹窗，脚本第 63–64 行加载旧验证码。旧账号迁移已裁剪，此处需确认按钮及弹窗内涉及旧能力的呈现方式。                                                                                            |
| `/register`            | 旧认证路由无注册视图                                                                                    | `pages/auth/RegisterPage.vue`                                   | 保留策略门控、现有字段与注册结果。需要确认保留现有 Rhenium 视图还是复用旧认证卡片作为注册容器，无法执行一对一旧页截图对照。                                                                                                                                                     |
| `/change-password`     | `src/auth/views/ChangePassword.vue`；普通改密模板为 `src/user/views/ProfileView.vue:96–115`             | `pages/auth/ChangePasswordPage.vue`                             | 现有会话状态选择两个改密操作。普通改密有当前密码字段且原本内嵌于资料页，须确认独立路由如何承载该区域。                                                                                                                                                                          |
| `/`                    | `src/common/views/Index.vue`                                                                            | `pages/HomePage.vue`                                            | `features/portal` 提供置顶排序公告，最多首批五条。第 4–10 行的欢迎图区按已批准例外处理；旧 `logo.png` 与当前同名资源字节一致，仍须按已确认条件判断是否为合适站点图。第 33–49 行页脚文字同品牌决策。                                                                             |
| `/notices/:noticeId`   | `src/common/views/NoticesView.vue` 的正文 `MdPreview` 与历史栏                                          | `pages/portal/NoticePage.vue`                                   | 公告列表/详情、历史选中项和日期接 `features/portal`，Markdown 使用已审阅的安全处理。第 8–11 行作者名可绑定当前公开 `NoticeDto.author` 的昵称或用户名。后端查询会填充作者摘要，字段可空；空值呈现与作者区布局待确认。若原组件无法接入安全边界，先列明渲染结构影响再确认。        |
| `/users/:userId`       | `src/user/views/ProfileView.vue` 的 Card/Avatar/Tag/TabMenu                                             | `pages/portal/PublicProfilePage.vue`                            | 第 7–16 行头像、角色和学校可绑定公开 DTO；第 21–50 行统计接服务端数据，排名可空。第 71–90 行公开邮箱和私信无对应能力。缺值、入口和区域布局逐项确认。                                                                                                                            |
| `/settings/profile`    | `src/user/views/ProfileView.vue:53–94` 的本人编辑；`src/user/components/ProfileInfo.vue` 未被该路由挂载 | `pages/portal/ProfileSettingsPage.vue`                          | 接本人资料、昵称权限、字段白名单、头像上传。旧昵称和本人邮箱可接更新契约。旧第 67 行标签写作「用户名」，实际绑定昵称。头像上传及新增个人字段的落位和独立页布局待确认。                                                                                                          |
| `/ranking`             | 无全站排行视图；`src/homework/components/RankingComponent.vue` 属于赛内榜单                             | `pages/portal/RankingPage.vue`                                  | 复用真实全站排行和服务端排序分页。须确认现有 Rhenium 视图及其导航入口，无一对一旧页截图。                                                                                                                                                                                       |
| `/problems`            | `src/problem/views/ProblemIndex.vue`                                                                    | `pages/problems/ProblemsPage.vue`                               | 接 `features/problems` 的题库、URL 筛选分页、标签及随机题。第 26–33 行 HDU/POJ、第 42–51 行个人状态、第 106–130 行各评测结果统计缺现有数据或属已裁剪功能；保持已批准的业务裁剪并记录列及侧栏影响。                                                                              |
| `/problems/:problemId` | `src/problem/views/ProblemDetail.vue`、`src/common/components/AccessDenied.vue`                         | `pages/problems/ProblemPage.vue`、`components/AccessDenied.vue` | 接题目详情、样例复制、题面安全渲染和拒绝状态。第 10、101 行分别为 70% 主栏和固定 25% 侧栏；第 26–36、104–164、184 行起的模式/分数、远程标记、提供者、个人结果及提交区依契约和已批准裁剪处理。第 40–65、94–97 行旧按题号使用原始 HTML 的分支接现有安全渲染，观察组件与排版差异。 |
| `/forbidden`           | `src/common/components/ForbiddenView.vue`，挂在主壳层内                                                 | `pages/ForbiddenPage.vue`                                       | 接当前页面返回和重新登录入口。旧提示的操作与当前 Rhenium 状态页逐项核对。                                                                                                                                                                                                       |
| 未知地址               | `src/common/components/NotFound.vue`，挂在 `App.vue` 的 `app` 出口                                      | `pages/NotFoundPage.vue`                                        | 沿用当前兜底路由和首页跳转，旧 404 页独立于主壳层。当前页面与壳层关系的差异须记录。                                                                                                                                                                                             |

共享异常、加载、空态沿现有应用与业务状态触发。旧模板有对应展示时使用其挂载组件（如题目详情的 `ProgressSpinner` 和 `AccessDenied`）；其余状态记录旧版是否提供对应节点，并核对 Rhenium 提示及其落位。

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
| `src/common/routes/notFoundRoutes.ts`                                 | `/:pathMatch(.*)*`                                                                                                            | 迁入实际挂载的旧 404 视图，连接当前兜底路由。                                     |

参考 `src/common/utils/router.ts`，总 Router 组合了以上模块；`group` 页面由 `src/admin/routes/adminRoutes.ts` 关联组件，不是单独 Router 模块。其需求裁剪结论来自需求基线，而非“源码无路由”。

## 原 V00 路由与契约盘点结果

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

原业务范围决定继续有效。新版视觉取舍及验收见上表和 [classic 视觉基线](classic-design.md)。壳层对照见 [V01 记录](v01.md)，逐页视觉对照另行执行。
