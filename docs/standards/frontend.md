# Frontend Standards

- Node 版本按 CI 固定，包管理器仅用根目录与前端 manifest 指定的精确版本 `pnpm`。在 `frontend/` 用 `pnpm install --frozen-lockfile`，禁止引入 `bun.lock` 或 `package-lock.json`。
- 通过 `vite.config.ts` 和前端脚本使用 `vp check`、`vp test --run`、`vp build`、`vp fmt` 运行 Oxlint、Oxfmt、Vitest 与构建。禁止另加 `.eslintrc`、`.prettierrc`。
- HTTP 请求统一经 `frontend/src/api/` 用 `openapi-fetch` 和 `frontend/src/api/generated/schema.d.ts`，禁止手写重复请求响应类型或使用 `any`。生成物只读，变更按[数据与 API 规范](database-and-api.md)执行。
- Handle authentication, user-provided content, file names, and rendered markdown as untrusted input.

## Vue 前端架构（classic 首期）

本轮交付一个 `classic` 主题，使用 Vue 3 + TypeScript + PrimeVue。直接迁入旧 Vue 站点实际挂载的视图、展示组件、原样式和资源。保留各视图的 SCSS、TailwindCSS utility、组件和响应式行为，按旧入口顺序加载样式。先恢复导航和全局壳层，对照通过后再逐页恢复 V01–V04。

### 页面与模块职责

Vue 应用维护唯一的路由表。路由确定页面标识，共享业务层提供数据与操作，classic 承载旧视图结构及展示交互。各目录职责如下。

| 位置 | 职责 |
| --- | --- |
| `app/` | Vue 启动、唯一 Router、会话、访问控制、全局错误处理与共享基础设施。 |
| `api/`、`features/` | 通过生成契约访问 HTTP API；按业务组织查询、校验、提交、评测轮询和页面状态。 |
| `theme/` | 保持轻量的页面标识和 classic 视图边界；不引入当前无消费者的多主题偏好/加载机制。 |
| `themes/classic/` | 实现 classic 布局、页面、导航、组件和样式；PrimeVue 为主要组件库。 |

页面视图不得复制业务请求或改变业务规则。未来其他主题可以采用不同页面布局与数据呈现；共享范围限于业务数据和操作、权限规则及与布局无关的领域能力。

### 外观与用户工作状态

classic 保留旧版 DOM 层级、区域顺序、尺寸、控件、字段排列、断点和交互。无法直接迁入时记录源文件、具体位置、原因和视觉或交互影响，取得用户确认后再修改对应区域。本地明暗模式继续由 classic 提供。代码草稿、编辑器历史、表单输入、筛选分页、提交请求与评测轮询应由适当的业务/应用状态维护，避免页面销毁造成工作丢失。

### 前端约束

- 只使用根与 `frontend/package.json` 锁定的 pnpm；生成契约只读，不手写重复 DTO，不使用 `any`。
- 使用 Vue 生态并与项目 Vite+、Oxlint、Oxfmt、Vitest 配套；不得残留 React 运行时或引入第二套应用。
- 旧版视图按实际使用的组件、utility class、SCSS 和资源直接迁入 classic。保留 Rhenium 的 API 封装、DTO、路由守卫和权限。组件与样式版本的可观察差异通过新旧运行对照核实。
- 认证、用户内容、文件名和渲染 Markdown 一律视为不可信输入。
- 新增页面需登记统一 PageId 并复用共享业务接口。本轮只验收 classic；未来新增正式主题前，须先审核覆盖范围和跨主题业务一致性要求。

## Vue 重构计划与技能

按 [`frontend/docs/roadmap.md`](../../frontend/docs/roadmap.md) 分批实施。本轮为 V01–V04 的 classic 界面恢复。需求基线、OpenAPI、handler 挂载和权限规格决定可接线的能力。逐页保留等价数据、角色、主题和视口下的新旧截图与交互结果。

视图不复制 API 请求、DTO 或权限判断。classic 页面须确保数据、操作和权限符合 Rhenium 契约，并精确沿用旧版页面布局与数据排列。未来第二主题及账户偏好同步需先走 OpenSpec 审阅。

### 前端技能调用时机

| 技能 | 调用时机 |
| --- | --- |
| `typescript-strict` | 开启或修复严格类型检查、建立 API/业务/视图间类型安全边界时。 |
| `typescript-advanced-types` | 复杂泛型、映射类型或条件类型能显著改善真实类型边界时；普通数据模型不调用。 |
| `web-design-guidelines` | 页面交互完成后审查可访问性、键盘操作、响应布局和界面细节时。 |
| `mattpocock-skills` | 按任务选择 `codebase-design`、`domain-modeling`、`prototype`、`tdd`、`code-review` 或 `diagnosing-bugs`。 |

按阶段选择技能，不要求每个任务无差别调用。示例中的框架、包管理器与类型写法须适配本项目 Vue、Vite+、pnpm 和严格类型约束。
