> **V00 更新说明：** 本文中 2026-12-16 的 B00/B01 结果是 React 阶段历史记录。V00 的当前验证见文末；这些结果不代表 Vue + PrimeVue 已验收。

# 分批验收与历史检查记录

视觉基线见 [B01.4 实机校准和四组截图](b01-4.md)，样式约定与回归记录见 [B01.5 Tailwind 工程化](b01-5.md)。

## B00 · 2026-12-16

分支 `refactor/frontend`，起点 `ebb7ff7`。结论基于当时工作区，包含已有未提交变更。Node v24.23.0、pnpm 12.23.0。

| 检查                                          | 结果                                                                                                                                                           |
| --------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 旧路由与目标表                                | 71 条声明归并为 62 个旧路径，全部有去向。58 个拟注册 PageId，包含新增页面，未开发。                                                                            |
| HTTP 静态检查                                 | 89 条路径、110 个方法与路径组合，均匹配 Rust 路由声明及 TS 路径引用。9 组名称冲突影响 34 个操作，见 [G01](api-coverage.md)。                                   |
| `make verify-contracts`（Rhenium 根目录）     | 六项通过，包括导出、重新生成临时类型与只读比对。                                                                                                               |
| `pnpm exec tsc --noEmit`                      | 未通过。`src/api/client.test.ts` 第 1 行无法解析 vitest，第 24、58 行 GET 参数数量错误。`src/api/client.ts` 第 4、18、25 行缺少 ImportMeta.env 类型，共 6 条。 |
| `pnpm exec tsc --noEmit --skipLibCheck false` | 诊断检查确认 `schema.d.ts` 的 operations 重名属性，包含 TS2300。保持现有编译配置不变。                                                                         |
| `pnpm test`、`pnpm build`                     | 2 个测试文件、4 项测试通过，初始化页面构建成功。尚无业务流程测试。                                                                                             |
| 浏览器与运行服务                              | 未启动旧站和业务栈。旧站截图、实际账号权限、API 联调、真实判题及跨设备验证未覆盖。                                                                             |

`pnpm check` 在格式化本批新增 Markdown 后通过。文档交叉校验覆盖本地链接、路由集合、PageId 唯一性、方法与路径组合及批次编号。

B01 优先复核生成键和前端类型环境，再接入依赖这些操作的页面。`/api/languages` 的 `list` 与测试点及反馈列表重名，修复后复测 GET 签名。不得通过关闭检查、强转或复制 DTO 规避。

## 每批执行

1. 核对[批次范围](roadmap.md)、[页面矩阵](migration-matrix.md)、[接口](api-coverage.md)和角色条件。记录本次数据、依赖与未覆盖场景。
2. 在 `frontend` 运行 `pnpm check`、`pnpm exec tsc --noEmit`、`pnpm test`、`pnpm build`。在上级运行 `make verify-contracts`。最终批次再运行 `make check`。分开记录已有错误和本批新增错误。
3. 逐页验证正常、加载、空数据、请求失败重试、未登录、无权限、不存在、大数据、刷新直达、返回恢复及提交失败保留输入。账号覆盖访客、首次登录、本人、他人、参赛者、协作者、受限管理人员和系统管理员，按业务选取。
4. 验证主题注册、失败回退、明暗、键盘焦点、内容锚点、草稿与进行中请求。使用同一数据按[视觉基线](classic-design.md)比对。桌面 1920×1080、1440×900、1366×768，平板 768×1024，手机 390×844。
5. B05 验证真实提交闭环和只发送一次。B06 验证准入、赛内外隔离和排名。B09 验证出题、测试点变更和重判。B10 验证组织者到参赛者完整链路。B12 验证跨设备偏好、生产深链接及全量矩阵关闭。

## 批次报告模板

- 批次、工作区版本、完成内容及与原方案的差异
- 页面、路由、接口、权限与测试数据
- 新旧视觉对照及交互结论
- 核心流程、检查命令与实际结果
- 未覆盖项、问题、责任批次和关闭条件
- 本批审核结果与下一批范围

## B01 · 2026-12-16

[验收报告](b01.md)记录本批结果。B00 的类型问题已经修复。后续保留 `pnpm exec tsc --noEmit --skipLibCheck false` 和 `pnpm run test:e2e`，继续检查生成声明与浏览器流程。

- [B02 登录、注册、会话与访问控制验收](b02.md)

## V00 · Vue 迁移计划文档验证（2026-12-17）

- `pnpm check`（`frontend/`）：通过，Oxfmt 51 个文件、Oxlint 30 个文件无格式/规则问题。首次运行提示 4 个 Markdown 格式问题，针对性格式化后复跑通过。
- `pnpm exec tsc --noEmit`（`frontend/`）：通过；这只验证当前 React 基线代码，不是 Vue 编译验证。
- `pnpm exec openspec validate --all --strict`（仓库根）：29 项通过，包括本 Change；本 Change 使用 `skip_specs: true`，因为计划范围是实现架构替换，不更改业务行为规范。
- `make verify-contracts`（仓库根）：6 项通过，只读校验且未改写生成契约。
- Markdown 相对链接检查：255 个链接，内部链接缺失 0；旧 Vue 源码链接按当前外部 checkout 根验证，缺失 0。此链接检查为本次临时只读扫描，尚未沉淀为专用仓库脚本。
- 旧 Vue 十个路由模块已与迁移矩阵逐项对齐：71 条 `path` 声明、62 个唯一旧路径全部覆盖；58 个唯一目标 PageId 与 route-map 一致。OpenAPI 89 条路径/110 个操作与 API 覆盖表一致，所有 A 编号（含 `A34–A39` 区间）均有定义，handler 源码锚点存在。旧账号/密码/SSO 迁移与 FPS 整题导入已确认不做；群组、私信、远程判题按需求基线裁剪；本轮仅交付 classic，不做第二主题或账户偏好同步。当时尚未建立 Vue 应用，因此未运行 Vue 构建或浏览器验收；V01 的相关验证见 [V01 报告](v01.md)。

正式批次验证命令以 Vue 工程接入后实际脚本为准；目标仍为 `pnpm check`、`pnpm exec tsc --noEmit`、`pnpm test`、`pnpm build`、`make verify-contracts` 及适用的 Playwright 流程。

## V01 · Vue 工程基础与 classic 壳层（2026-12-17）

详见 [V01 验收报告](v01.md)。`pnpm check`、`pnpm exec tsc --noEmit`、`pnpm test`（8 项）、`pnpm build`、`PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`（6 项）和 `make verify-contracts`（6/6）通过。Playwright bundled Chromium 不在机器上，已使用系统 Chrome 完成本批浏览器验收。真实业务联调不属于 V01，尚未运行。

## V03 · 门户、公告、资料与排行（2026-12-17）

本批按同级旧 Vue 的页面区域、信息顺序、相对宽度和数据排列复刻 classic 页面。欢迎图片资源缺失时保留旧版尺寸的空白区域。公告正文使用禁用原始 HTML 的 Markdown 渲染，并通过 DOMPurify 白名单清理。Security 复用 `/change-password`，Appearance 复用顶部栏本地明暗开关，不注册重复设置页。

| 检查                                                     | 结果                                                                |
| -------------------------------------------------------- | ------------------------------------------------------------------- |
| `pnpm fmt`（`frontend/`）                                | 通过，62 个文件                                                     |
| `pnpm check`（`frontend/`）                              | 通过，格式与 lint 无问题                                            |
| `pnpm exec tsc --noEmit`（`frontend/`）                  | 通过                                                                |
| `pnpm test`（`frontend/`）                               | 通过，6 个测试文件、20 项测试                                       |
| `pnpm build`（`frontend/`）                              | 通过，生产构建完成                                                  |
| `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`（`frontend/`） | 通过，17/17。使用系统 Chrome，Vite 服务因沙箱监听限制在授权环境启动 |
| `make verify-contracts`（仓库根）                        | 通过，6/6，只读且未改写生成契约                                     |
| `pnpm exec openspec validate --all --strict`（仓库根）   | 通过，29/29                                                         |
| `git diff --check`                                       | 通过                                                                |

浏览器覆盖首页 1920、1440、1366、768、390 像素无水平溢出、公告双栏与安全 Markdown、公开资料隐私字段、个人资料差异提交与头像 multipart 上传、昵称权限和服务端拒绝、排行服务端顺序与分页、认证回归及 403/404 状态。测试使用隔离 API mock，不代表真实服务、数据库、对象存储或生产图片资源已联调。

未覆盖项包括真实后端联调、真实上传文件魔数校验、真实角色权限配置和生产图片资源。V03 已达到代码和自动化验收门槛，等待用户验收后再启动 V04。

## V04 · 题库与题目详情（2026-12-17）

本批按旧 Vue `ProblemIndex.vue` 和 `ProblemDetail.vue` 恢复并使用旧项目 TailwindCSS utility class，保留双栏比例、区域顺序、表格列顺序和样例排列；不支持的个人 AC/逐状态统计/作者/提交入口按用户确认裁剪。题面使用禁用原始 HTML 的 Markdown，图片仅允许 `/api/uploads/problem/<filename>`，数学公式使用 KaTeX `output: html` 并经 DOMPurify 清理。

| 检查                                                     | 结果                                                  |
| -------------------------------------------------------- | ----------------------------------------------------- |
| `pnpm fmt`（`frontend/`）                                | 通过，70 个文件                                       |
| `pnpm check`（`frontend/`）                              | 通过，格式与 lint 无问题                              |
| `pnpm exec tsc --noEmit`（`frontend/`）                  | 通过                                                  |
| `pnpm test`（`frontend/`）                               | 通过，8 个测试文件、24 项测试                         |
| `pnpm build`（`frontend/`）                              | 通过，包含 KaTeX 资源                                 |
| `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`（`frontend/`） | 通过，19/19。使用系统 Chrome，Vite 服务在授权环境启动 |
| `make verify-contracts`（仓库根）                        | 通过，6/6，只读且未改写生成契约                       |
| `pnpm exec openspec validate --all --strict`（仓库根）   | 通过，29/29                                           |
| `git diff --check`                                       | 通过                                                  |

浏览器覆盖题库列表和详情的正常加载、题目表格字段顺序、双栏布局、空态/错误态、题面 XSS、题目图片白名单、样例和路由直达。单元测试覆盖 URL 查询规范化、分页边界、随机页策略和题面 Markdown/公式清理。测试使用隔离 API mock，不代表真实后端、数据库、对象存储和生产图片资源已联调。

V04 尚未提交，待用户验收后再提交并进入 V05。

### V04 · TailwindCSS 布局回归（2026-12-17）

根据用户对视觉差异的反馈，本次将 V01–V04 已迁移页面的布局层统一改为旧项目同源的 TailwindCSS utility class：认证卡片、顶部栏、首页公告、公告详情双栏、用户资料、排行榜、题库和题目详情均不再依赖大段页面布局 CSS；保留 PrimeVue 组件、Markdown/表格必要的内容样式和测试定位 class。信息顺序、桌面双栏比例及窄屏折叠顺序保持不变。

| 检查                                                   | 结果                            |
| ------------------------------------------------------ | ------------------------------- |
| `pnpm exec vp fmt`（`frontend/`）                      | 通过                            |
| `pnpm check`（`frontend/`）                            | 通过，72 个文件                 |
| `pnpm exec tsc --noEmit`（`frontend/`）                | 通过                            |
| `pnpm test`（`frontend/`）                             | 通过，8 个测试文件、24 项测试   |
| `pnpm build`（`frontend/`）                            | 通过                            |
| `make verify-contracts`（仓库根）                      | 通过，6/6，只读且未改写生成契约 |
| `pnpm exec openspec validate --all --strict`（仓库根） | 通过，29/29                     |
| `git diff --check`                                     | 通过                            |

`PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e` 本次未能启动 Vite webServer，运行环境在 `/run/user/1000/fnm_multishells` 创建 symlink 时被只读文件系统阻断；未将该次结果记为通过。此前 V04 专项实现的 19/19 浏览器结果仍见上方记录，需在可启动 webServer 的环境复跑本次视觉回归。

## V00 · Classic 源码直迁盘点复核（2026-12-17）

本次交付 [源码、目标文件及差异清单](v00-findings.md)和[新旧对照规程](classic-design.md)。检查针对当前 V01–V04 实现，应用代码和测试文件未修改。Node v22.23.1、pnpm 12.23.0。

| 命令或检查                                                                                           | 结果                                                                                                                                                                                               |
| ---------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Markdown 链接、旧组件路径和目标路由只读扫描                                                          | 通过。12 个已注册路由有对应目标视图；19 个旧 Vue 文件引用及 14 个布局 SCSS 文件存在。核对 89 条 OpenAPI 路径、110 项操作，以及现有公告作者摘要。                                                   |
| `pnpm check`、`pnpm exec tsc --noEmit`、`pnpm build`（`frontend/`）                                  | 通过。                                                                                                                                                                                             |
| `pnpm test`（`frontend/`）                                                                           | 通过。8 个文件、24 项。                                                                                                                                                                            |
| `make verify-contracts`                                                                              | 通过。6/6 项，生成物一致。                                                                                                                                                                         |
| `pnpm exec openspec validate --all --strict`、`pnpm exec openspec validate --archived`               | 通过。29/29 项当前校验、13/13 项归档校验。                                                                                                                                                         |
| `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`（`frontend/`）                                             | 12 项通过、7 项失败。默认沙箱无法监听本机端口，授权环境实际跑完。认证壳、公告、公开资料、排行榜、题库、题目详情有 6 个用例依赖视图中已不存在的选择器。另一个会话重试用例的确认按钮被固定顶栏遮挡。 |
| `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e -g 'session restoration failure' --trace on --timeout 8000` | 复现超时。动作追踪确认当前固定 `header` 拦截重试按钮的指针事件，待壳层恢复时随会话告警区域验证。                                                                                                   |
| 旧站临时副本执行 `npm ci --offline --ignore-scripts --no-audit --no-fund`                            | 退出码 1，npm 以 `EALLOWGIT` 拒绝旧 lock 中通过 Git SSH 引用的 `@codemirror/theme-one-dark`。旧 checkout 保持只读，未启动旧站。                                                                    |
| `git diff --check`                                                                                   | 通过。                                                                                                                                                                                             |

**未验证**　旧版实际组件和样式渲染、两侧断点和手机菜单、新旧截图及交互对照、真实后端业务联调。本次 Chrome 用例使用隔离请求，只覆盖当前实现。历史验收和 V00 基线结果不能代替源码迁入后的逐页验收。

## V01 · Classic 旧壳层迁入（2026-12-17）

源码、接线、已批准差异和成对截图见 [V01 对照记录](v01.md)。使用 Node v22.23.1、pnpm 12.23.0 和系统 Chrome。双边浏览器对照以本地隔离请求提供等价数据。旧版副本使用同版本注册表包处理编辑器的 Git 依赖，Vite 预编译缓存移出临时目录以避免配额错误。

| 命令或检查                                                                                                                                                                   | 结果                                                                                                                                                            |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm install --frozen-lockfile --offline`（`frontend/`）                                                                                                                    | 通过。锁文件一致。Sass 的预编译文件监听包保留，生命周期脚本禁用。                                                                                               |
| `pnpm check`、`pnpm exec tsc --noEmit`（`frontend/`）                                                                                                                        | 通过。                                                                                                                                                          |
| `pnpm test`、`pnpm build`（`frontend/`）                                                                                                                                     | 通过。8 个测试文件、24 项。原 SCSS 的 `@import` 有 Sass 弃用提示，按源码迁入边界保留。                                                                          |
| `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e -g 'MegaMenu\|centered card\|legacy portal\|session restoration\|redirected\|first password\|forbidden and unknown'`（`frontend/`） | 11/11 通过，含移动菜单、键盘导航和已恢复可点击的会话重试。                                                                                                      |
| `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`（`frontend/`）                                                                                                                     | 15/20 通过。公告、公开资料、排行榜、题库和题目详情的 5 个既有测试仍因旧选择器失效而失败。页面级断言留待对应页面源码迁入时更新。                                 |
| `make verify-contracts`                                                                                                                                                      | 6/6 通过，生成物一致。                                                                                                                                          |
| `pnpm exec openspec validate --all --strict`、`pnpm exec openspec validate --archived`                                                                                       | 29/29 项、13/13 项通过。                                                                                                                                        |
| `git diff --check`                                                                                                                                                           | 通过。                                                                                                                                                          |
| 本地 Chrome 双边壳层对照                                                                                                                                                     | 保留桌面、手机、断点前后和认证壳及 Toast 截图。检查组件、位置、尺寸、菜单顺序、点击、点外关闭、导航、高亮、历史返回和键盘。获准补接旧版两项键盘行为及常驻重试。 |

**未验证**　V02–V04 及已有状态页的逐页旧版模板对照、真实服务端会话与业务联调。403 和 404 的当前路由行为已在 Chrome 跑通。

## V02 · Classic 认证视图迁入（2026-12-17）

[V02 记录](v02.md#旧视图直迁)包含逐页来源、业务接线、用户确认、12 组新旧对照和当前注册页截图。四组视口的登录、首次及普通改密字段和主按钮在各自表单内的尺寸与相对位置一致。注册页旧版对照未验证，原因是旧路由没有挂载注册视图。

前端检查、类型检查、24 项单测、构建、契约 6/6、活动 OpenSpec 29/29、归档 13/13 均通过。Chrome 认证专项 6/6，全量 15/20。公告详情、公开资料、排行、题库和题目详情保留 V00 记录的 5 项选择器失败。真实服务端联调未验证。

## V03 · Classic 门户迁入（2026-12-17）

[V03 记录](v03.md)包含逐页来源、业务接线、确认差异和 20 组新旧对照。全站排行没有可配对的旧视图，旧页对照未验证。当前排行沿用现有模板。

前端检查、类型检查、24 项单测、构建、契约 6/6、活动 OpenSpec 29/29、归档 13/13 均通过。Chrome V03 专项 10/10，全量 18/20。剩余 2 项是 V04 题库和题目详情的既有选择器失败。真实服务端联调未验证。

## V04 · 旧题库与详情视图直迁（2026-12-17）

见 [V04 逐页记录](v04.md)。旧版与当前版以等价隔离请求对照 12 个视口，每个视口检查题库、题面和题目 403，共 36 组。对照经过旧版导航边界、题库与详情折叠边界以及 403 操作区边界。Chrome 158、Node v22.23.1、pnpm 12.23.0。

- `pnpm check`、`pnpm exec tsc --noEmit`、`pnpm test`（24/24）和 `pnpm build` 通过。
- `PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e --workers=2` 全量通过 21/21，其中 V04 3/3。
- `make check` 普通沙箱运行时，Rust 的回环 HTTP 测试因监听权限受限失败。允许回环监听后重新执行通过，含 Clippy、Rust 测试、契约只读比对 6/6 及前端检查与单测。生成契约无变化。
- `make fmt-check`、`make openspec-validate`、`make openspec-archived` 和 `git diff --check` 通过。

字宽、键盘及 403 Toast 的最终决定见 [V04 收尾记录](v04.md#v04-收尾)。

## V04 · 收尾验收（2026-12-18）

补验现有应用出口。异步视图等待时显示共享加载状态，组件渲染异常及路由模块加载失败时显示通用错误并可返回首页。返回按钮在成功导航后清除错误，避免再次挂载出错页面。旧 `src/App.vue` 的应用出口只有路由进度条与 Toast，独立加载和错误回退视图的一对一旧版对照未验证。

- 前端 `pnpm check`、`pnpm exec tsc --noEmit`、`pnpm test`（28/28）和 `pnpm build` 通过。Chrome 全量回归 43/43，新增延迟和失败的路由模块加载回归。
- 复测直接迁入的通用状态页，覆盖 1440、992/991、961/960 和 390px。403 在主壳，404 用独立应用出口。旧新桌面卡片均宽 500px，实际验证键盘返回和直达回首页。题库、题目详情和题目 403 重跑 12 个视口。题目警告与卡片分别确认，3 秒后只收起警告。
- 根目录 `make check`、`make fmt-check`、`make openspec-validate`（32/32）、`make openspec-archived`（13/13）和 `git diff --check` 通过。契约只读比对 6/6。
