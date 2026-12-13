# Frontend Standards

- Node is pinned in CI; pnpm is activated at the exact version declared by the root and frontend package manifests. Install with `pnpm install --frozen-lockfile` in `frontend/`.
- Use Vite+ commands (`vp check`, `vp test --run`, `vp build`, `vp fmt`) as exposed by the frontend scripts. Do not add parallel ESLint/Prettier configuration without an explicit decision.
- HTTP calls use `openapi-fetch` with `frontend/src/api/generated/schema.d.ts`. Do not hand-maintain duplicate HTTP request/response types or use `any` to bypass contract errors.
- `schema.d.ts` is generated from OpenAPI and must not be edited manually. Run `make sync-contracts` only when intentionally updating generated contracts; ordinary validation uses `make verify-contracts` and must not rewrite the worktree.
- Handle authentication, user-provided content, file names, and rendered markdown as untrusted input.

## 多主题前端架构（开发指引）

首期规划两套由用户主动选择的全站主题，优先设计桌面端。具体视觉风格待定。每套主题独立实现所有页面，包括登录、做题、竞赛、管理和错误页。用户在同一 URL、身份和业务状态下看到的数据、可执行的操作、权限和操作结果必须一致。

### 如何组织页面

一个 React 应用维护一份路由表。路由确定页面标识，共享业务层提供页面数据和操作，主题注册表按主题与页面标识加载对应视图。下面是 `frontend/src/` 下建议的职责划分。

| 建议位置 | 职责 |
| --- | --- |
| `app/` | 路由、会话、访问控制和共享的 `QueryClient`。切换主题时保持这些实例和当前路由。 |
| `api/`、`features/` | 通过生成的契约调用 HTTP 接口。按业务组织查询、校验、提交、评测轮询和页面状态。向视图提供数据、可用操作和执行状态。 |
| `theme/` | 管理主题标识、用户偏好、页面注册表和按需加载。用统一的页面标识和各页的 TypeScript 接口检查注册是否完整。 |
| `themes/<id>/` | 每个主题独立实现页面、导航、组件、样式及组件内部的数据排列。主题内按需复用模板。 |

例如，提交记录页的共享层提供当前用户可见的记录、筛选条件、翻页和查看详情操作。一个主题可以把判题状态、耗时和内存排成表格列，另一个可以把状态放在卡片标题、资源用量放在卡片底部。列定义、卡片结构和按钮位置由各主题决定。跨主题可共享编辑器模型、键盘操作等与排版无关的能力。

### 选择、预览和保存

用户可在个人菜单快速切换，或在外观设置页预览后应用。预览期间保留原偏好。访客的选择保存在当前浏览器，登录用户的选择通过独立的账户偏好接口跨设备同步。登录时优先采用已保存的账户选择，其次沿用访客选择，两者均缺失时使用应用默认主题。

账户主题偏好接口和持久化仍待实现。实施前按 [OpenSpec 工作流](openspec-workflow.md) 审阅接口、存储方案和契约变更。

### 切换时保留用户工作

1. 按需加载目标主题的当前页面和样式。加载成功后再替换视图，失败时保留当前页面与偏好。
2. 在主题视图之外维护代码草稿、语言、编辑器模型与撤销历史、表单输入、筛选和分页状态。提交请求和评测轮询由共享业务层管理，切换时沿用正在进行的任务。
3. 新视图就绪后恢复焦点、光标和选区。布局高度变化时，按题面章节或记录标识等内容锚点恢复阅读位置。

### 新增页面或主题时如何验收

- 新增页面时，在统一路由表登记页面标识，定义一次数据与操作接口，在每套主题中分别实现并注册视图。新增主题时，对照同一份路由表检查全站覆盖。
- 用相同账号和数据在各主题验证关键流程，包括权限受限、加载、空数据和请求失败场景。分别验收各主题的布局和组件展示。
- 在编辑代码、筛选列表和等待评测时往返切换，检查草稿、阅读位置和筛选条件能否恢复，确认同一次提交只发出一个请求。覆盖访客刷新、登录偏好冲突和跨设备读取。


## 旧 Vue 前端重构计划

### 验收范围与迁移原则

旧版 `Distributed-OnlineJudge-Vue-main` 的全部现有页面和业务流程构成首主题的最终功能验收基线。迁移保留旧版信息结构与视觉辨识，允许改善交互、桌面端布局和无障碍体验。按业务流程分批交付，先实现当前 Rhenium API 契约和路由实际支持的能力。旧版消息、群组等尚无对应后端能力的页面进入 API 能力缺口清单，待后端契约与实现完成并经评审后纳入前端批次。

Rhenium 的 HTTP 路由实现可以位于各业务 crate，`rhenium-api` 负责组合并通过 `build_router` 挂载。判断某项能力是否可进入前端批次时，应逐项检查业务实现、路由是否挂载、OpenAPI 契约是否暴露以及运行依赖是否可用。crate 的目录位置本身不代表该能力不可用。前端请求仍通过 `openapi-fetch` 和生成的 `schema.d.ts`，旧 Vue API 路径与 DTO 不作为新前端契约。

### 分阶段实施与验收

| 阶段 | 范围 | 完成条件 |
| --- | --- | --- |
| 1. 页面与能力盘点 | 对照旧版路由、角色、页面、关键业务流程和 API，建立逐项验收矩阵。记录 Rhenium 能力的实现 crate、`build_router` 挂载情况、OpenAPI 契约覆盖及运行依赖。 | 每个旧版页面和关键操作都有归属、API 能力结论和后续安排；缺口单独列项。 |
| 2. 前端基础与登录会话 | 建立共享路由、会话与权限处理、API 客户端、主题注册表和首个旧版风格主题的骨架。实现登录、会话恢复和登出等当前契约支持的操作。 | 登录态、访问控制、路由和主题视图注册可验证；相关加载、失败和权限状态有明确处理。 |
| 3. 题库 | 迁移题目列表、筛选/分页、题目详情及当前契约支持的相关操作。 | 对照验收矩阵验证数据、筛选、分页、详情、加载/空/错误状态与权限行为。 |
| 4. 提交主线 | 迁移代码编辑与提交、提交状态轮询、提交列表和详情中当前契约支持的部分。 | 验证提交请求、结果更新、草稿/筛选状态和关键错误路径；主题切换期间不重复提交且进行中的状态可恢复。 |
| 5. 其余已支持页面 | 依业务家族推进竞赛、用户功能和管理页面，每批先核对 API 能力与角色权限。 | 每批完成对应页面矩阵、权限和关键流程验收后再进入下一批。 |
| 6. 缺口补齐与全量回归 | 对消息、群组及其他缺少契约的能力按 OpenSpec 流程评审后补齐后端，再安排前端实现；完成首主题全部旧版页面的回归。 | 全量旧版验收矩阵关闭，契约检查、构建、测试、角色权限及桌面端关键流程验证通过。 |

每个页面从首批开始就进入主题注册表。当前交付先实现旧版风格主题，注册表提供页面覆盖检查能力。第二主题的具体视觉方案尚未确定，后续可独立设计与实现，但继续使用同一路由、业务操作和数据来源。两套主题可以采用完全不同的页面布局、信息呈现、组件结构和按钮位置，不为追求一致而强行共享页面模板。共享范围限于业务数据和操作、权限规则、与布局无关的领域能力，以及确实稳定的基础设施。

主题视图不得自行复制业务请求或改变业务规则。每批验收使用相同账号、权限和数据检查主题间的数据与操作一致性，并分别检查各自的布局和信息呈现。主题注册表完整性、TypeScript 检查、契约校验和该批关键流程测试均作为合并门禁。首批仅要求首主题可用，第二主题在其设计和实现阶段按全站页面清单验收覆盖。

### 前端技能调用时机

| 技能 | 调用时机 |
| --- | --- |
| `vercel-react-best-practices` | 编写或重构 React 页面、数据读取、状态组织和性能敏感交互时。 |
| `vercel-composition-patterns` | 设计可复用组件的组合接口，或现有组件出现过多布尔属性与条件分支时。 |
| `shadcn` | 安装、组合或定制 shadcn/ui 组件及 Tailwind 样式时。 |
| `typescript-strict` | 开启或修复严格类型检查、建立 API/业务/视图间类型安全边界时。 |
| `typescript-advanced-types` | 复杂泛型、映射类型或条件类型能显著改善真实类型边界时；普通数据模型不调用。 |
| `web-design-guidelines` | 页面交互完成后审查可访问性、键盘操作、响应布局和界面细节时。 |
| `mattpocock-skills` | 按任务选择对应子技能：`codebase-design` 用于模块接口和职责切分，`domain-modeling` 用于领域术语与流程，`prototype` 用于验证有争议的交互，`tdd` 用于关键业务行为测试，`code-review` 用于变更审查，`diagnosing-bugs` 用于故障诊断。 |

技能用于对应阶段的检查与方法指导，不要求每个任务无差别调用全部技能。具体主题视觉设计仍待后续讨论和审核。
