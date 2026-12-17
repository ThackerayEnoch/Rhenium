# Frontend Standards

- Node 版本按 CI 固定，包管理器仅用根目录与前端 manifest 指定的精确版本 `pnpm`。在 `frontend/` 用 `pnpm install --frozen-lockfile`，禁止引入 `bun.lock` 或 `package-lock.json`。
- 通过 `vite.config.ts` 和前端脚本使用 `vp check`、`vp test --run`、`vp build`、`vp fmt` 运行 Oxlint、Oxfmt、Vitest 与构建。禁止另加 `.eslintrc`、`.prettierrc`。
- HTTP 请求统一经 `frontend/src/api/` 用 `openapi-fetch` 和 `frontend/src/api/generated/schema.d.ts`，禁止手写重复请求响应类型或使用 `any`。生成物只读，变更按[数据与 API 规范](database-and-api.md)执行。
- Handle authentication, user-provided content, file names, and rendered markdown as untrusted input.

## Vue 前端架构（classic 首期）

本轮只交付一个 `classic` 主题，使用 Vue 3 + TypeScript + PrimeVue，并恢复旧 Vue 站点使用的 TailwindCSS utility 布局体系；页面布局和数据排列须 100% 复刻旧系统。PrimeVue 负责组件，TailwindCSS 负责旧版页面的网格、间距、尺寸、响应式折叠和排列，不得用大段自定义 CSS 替代旧版 utility 结构。窄屏只允许折叠区域并保留信息顺序。模块边界可支持未来增加主题，但不实现第二主题、主题切换/预览或账户主题偏好同步。若未来启动第二主题，需另行确定视觉方案并按 OpenSpec 审阅行为、状态保留和偏好契约。

### 页面与模块职责

Vue 应用维护唯一的路由表。路由确定页面标识，共享业务层提供数据与操作；classic 页面由清晰的页面/布局边界承载，避免把旧组件结构直接当作新架构。建议 `frontend/src/` 分为：

| 位置 | 职责 |
| --- | --- |
| `app/` | Vue 启动、唯一 Router、会话、访问控制、全局错误处理与共享基础设施。 |
| `api/`、`features/` | 通过生成契约访问 HTTP API；按业务组织查询、校验、提交、评测轮询和页面状态。 |
| `theme/` | 保持轻量的页面标识和 classic 视图边界；不引入当前无消费者的多主题偏好/加载机制。 |
| `themes/classic/` | 实现 classic 布局、页面、导航、组件和样式；PrimeVue 为主要组件库。 |

页面视图不得复制业务请求或改变业务规则。未来其他主题可以采用不同页面布局与数据呈现；共享范围限于业务数据和操作、权限规则及与布局无关的领域能力。

### 外观与用户工作状态

classic 页面布局、区域顺序、相对尺寸、控件位置和数据字段排列须 100% 复刻已确认的旧版基线。窄屏只允许折叠布局，同时保留旧版信息顺序和字段排列。classic 可以提供本地明暗外观设置；本轮不提供主题预览/切换或账户偏好跨设备同步。代码草稿、编辑器历史、表单输入、筛选分页、提交请求与评测轮询应由适当的业务/应用状态维护，避免页面销毁造成工作丢失。若未来增加主题切换，再定义懒加载失败回退、焦点/选区和内容锚点恢复要求。

### 前端约束

- 只使用根与 `frontend/package.json` 锁定的 pnpm；生成契约只读，不手写重复 DTO，不使用 `any`。
- 使用 Vue 生态并与项目 Vite+、Oxlint、Oxfmt、Vitest 配套；不得残留 React 运行时或引入第二套应用。
- PrimeVue 是首主题主要组件库。TailwindCSS 是 classic 的布局与响应式样式基线；旧版页面迁移应优先保留原有 utility class 和 DOM 层级。旧项目的依赖版本、API 封装、DTO、路由权限和后端行为不是新项目的规范来源。
- 认证、用户内容、文件名和渲染 Markdown 一律视为不可信输入。
- 新增页面需登记统一 PageId 并复用共享业务接口。本轮只验收 classic；未来新增正式主题前，须先审核覆盖范围和跨主题业务一致性要求。

## Vue 重构计划与技能

按 [`frontend/docs/roadmap.md`](../../frontend/docs/roadmap.md) 的 V00–V09 分批方案实施。本轮仅交付 classic，不实施第二主题或账户主题偏好同步。旧系统所有页面是盘点输入，不意味着必须保留每项旧能力；一期范围以需求基线、OpenAPI、handler 挂载和权限规格为准。PrimeVue 是 classic 的主要 UI 库，允许为清晰和效率调整布局及数据呈现。

视图不复制 API 请求、DTO 或权限判断。classic 页面须确保数据、操作和权限符合 Rhenium 契约，并精确沿用旧版页面布局与数据排列。未来第二主题及账户偏好同步需先走 OpenSpec 审阅。

### 前端技能调用时机

| 技能 | 调用时机 |
| --- | --- |
| `typescript-strict` | 开启或修复严格类型检查、建立 API/业务/视图间类型安全边界时。 |
| `typescript-advanced-types` | 复杂泛型、映射类型或条件类型能显著改善真实类型边界时；普通数据模型不调用。 |
| `web-design-guidelines` | 页面交互完成后审查可访问性、键盘操作、响应布局和界面细节时。 |
| `mattpocock-skills` | 按任务选择 `codebase-design`、`domain-modeling`、`prototype`、`tdd`、`code-review` 或 `diagnosing-bugs`。 |

按阶段选择技能，不要求每个任务无差别调用。示例中的框架、包管理器与类型写法须适配本项目 Vue、Vite+、pnpm 和严格类型约束。
