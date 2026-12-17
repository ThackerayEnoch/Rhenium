# V03 专项审阅方案：门户、公告与用户浏览

> **直迁更新**　本页保留原批次方案。当前页面来源、用户确认和验收见 [V03 直迁记录](v03.md)。现已批准使用现有旧欢迎图，首页页脚显示 Rhenium，保留浏览器推荐和 go-judge。当前 `NoticeDto.author` 可提供公开昵称或用户名。本人资料使用实际挂载的 `ProfileView.vue` 本人分支。

> **状态：已获用户批准，实施中。** 用户于 2026-12-17 同意本方案；明确要求公告正文以 Markdown 展示，欢迎图资源缺失时保留空白区域。本批在 V02 已提交的旧版认证布局基准之上，继续按用户要求以同级旧 Vue 的页面布局、模块顺序和数据排列为 100% 复刻参考。只迁移 Rhenium 已有契约和后端规格支持的内容；不复制旧 API、静态数据或未接通行为。

## 1. 目标与页面范围

| PageId / 页面 | 路径                 | 行为范围                                                                                                                                                                                               |
| ------------- | -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Home          | `/`                  | 旧版欢迎图/系统公告卡片/页脚的顺序与分区；公告最多先取 5 条；公共配置仅在其 schema 有可展示字段时使用。                                                                                                |
| Notice        | `/notices/:noticeId` | 主公告详情在左/主栏，历史公告在右侧栏，选中历史项切换详情；Rhenium `NoticeDto` 无作者显示名时不展示旧版伪造作者。                                                                                      |
| User          | `/users/:userId`     | 公开身份信息、公开 profile 字段、角色 badge、提交/AC/排名统计；按旧 ProfileView 信息区块和统计排列。公开资料只读，不在公开页编辑本人资料。                                                             |
| Profile       | `/settings/profile`  | 登录用户的个人资料与头像编辑；资料字段仅 `nickname/email/profile.school/major/real_name/signature`，用户名只读；头像走契约上传。昵称修改按钮/提交按 `user:update:nickname` 控制，服务端 403 仍须展示。 |
| Ranking       | `/ranking`           | 公开用户排行表与分页，字段严格使用 `UserRankItemDto`，按服务端给定排名展示。                                                                                                                           |

`Security` 复用 V02 的 `/change-password` 流程，不注册 `/settings/security` 页面。`Appearance` 复用顶部栏已有的本地明暗开关，不注册 `/settings/appearance` 页面。用户已确认这两项不重复造页。

## 2. 旧系统 1:1 视觉/排列映射

旧 checkout 为只读同级 `Distributed-OnlineJudge-Vue`：

- `src/common/views/Index.vue`：欢迎图卡片 → 系统公告卡片 → 页脚顺序和容器宽度/留白。保留结构；内容由 Rhenium API 真实数据替代。
- `src/common/views/NoticesView.vue`：公告主内容区与右侧历史栏、标题/元信息/正文的布局顺序。旧 API 有作者和 `createTime` 映射，但 Rhenium 列表/详情 DTO 不包含作者字段；不伪造作者。日期使用契约 `created_at`。
- `src/user/views/ProfileView.vue` 与 `src/user/components/ProfileStatistics.vue`：沿用资料头部、身份信息、统计卡片和操作区的信息排列；删除旧 `course/tag` 等不属于 Rhenium DTO 的字段、旧邮件/密码混合编辑、假统计及旧权限逻辑。
- `src/user/components/ProfileInfo.vue`：旧头像/基本信息分区作布局参考；移除硬编码 email/profile、未实现保存按钮、用户名编辑和混在资料页里的密码表单。真实资料编辑只使用 Rhenium 白名单字段。
- 旧系统没有与 Rhenium 公开排名相同的明确页面结构时，使用其用户列表/排名相关视觉线索；以本 Change 附件的字段、排序和分页为准，不补造字段。

视觉复刻指页面区域、信息顺序、对齐、相对宽度、卡片/表格和控件布局；浏览器尺寸不同可响应折叠，但不另行改版。欢迎图区域沿用旧版尺寸和位置；若 Rhenium 自有图片资源缺失，区域保持空白，不复制旧站品牌图，不放占位文字。不得继续显示 V01“业务未迁移”首页占位。

## 3. API / DTO / 规格核对

| 功能         | 契约/来源                                                                                    | 实施边界                                                                                                                                                                                       |
| ------------ | -------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 公开公告列表 | `GET /api/notices?page&page_size` → `PageData<NoticeDto>`                                    | 默认首页取前 5 条；公告列表按 API 顺序（置顶/优先级/时间）展示，不客户端重排。                                                                                                                 |
| 公告详情     | `GET /api/notices/{id}` → `NoticeDto`                                                        | 仅可见公告；404/隐藏统一呈现“公告不存在或不可见”；历史栏由同一列表 API 数据加载。                                                                                                              |
| 公共系统配置 | `GET /api/system/config` → `PublicSystemConfigResponse.data?: Record<string, never> \| null` | 当前契约没有配置字段；不得臆测站点名、欢迎词、推荐浏览器等由 API 配置。若返回空对象，页面不渲染空配置区。                                                                                      |
| 当前用户资料 | `GET /api/users/me` → `CurrentUserDto`                                                       | 只用于本人设置页；公开 User 页必须改用公开端点，严禁把完整 Me DTO 当公开数据。                                                                                                                 |
| 更新当前用户 | `PUT /api/users/me` → `UpdateMyProfileRequest`                                               | 可编辑昵称（需要 `user:update:nickname`）、email、profile 白名单。发送字段按有意修改组装，避免清空未编辑字段；保存后重新 GET 当前用户刷新。                                                    |
| 头像上传     | `POST /api/users/me/avatar` multipart `ImageUploadForm.file` → `UploadMediaDto.url`          | 使用真实 File，文件大小/类型做 UX 预检；服务器魔数和大小校验为最终依据；只显示服务器返回/刷新后的 `avatar_url`。用 openapi-fetch bodySerializer 构造 FormData，不自行设置 multipart boundary。 |
| 上传资源读取 | `GET /api/uploads/{category}/{filename}`                                                     | 拼 URL 仅接受可信 API 返回的 avatar URL；不能接受用户提供路径作为资源 URL，不自行推导文件名。                                                                                                  |
| 公开用户资料 | `GET /api/users/{id}` → `PublicUserProfileDto`                                               | 严格展示公开 DTO，不请求 Me、不呈现 email/student_no/账号状态等私有字段；404 明确空态。                                                                                                        |
| 排行         | `GET /api/users/rank?page&page_size` → `PageData<UserRankItemDto>`                           | 服务端决定稳定排序和禁用用户排除；分页参数写 query string，翻页使用服务端 page/page_size/total。                                                                                               |

所有请求仍经 `src/api/` 的 openapi-fetch 和生成契约。表单、Markdown、公告内容、上传文件名和 URL 都是不可信输入。公告 Markdown 使用禁用原始 HTML 的 `markdown-it` 渲染，再由 DOMPurify 按白名单清理；不得未经清理直接插入 HTML。

## 4. 页面状态与访问规则

- Home / Notice / User / Ranking 均为公开页面；无登录时同样可访问。
- `/settings/profile` 要求已登录。初始会话状态未确认时显示加载/错误重试，不闪现个人数据；401 按全局策略转登录并安全回跳，403 不隐藏为成功。
- 各数据区分别具备初始加载、成功、空列表、404、服务错误及重试状态。公告列表空时显示空态，不造示例公告；图片失败显示一致占位并有 alt。
- 公开 profile 的用户 id 必须经 Router 参数解析为正整数；无效 id 在发请求前显示 404/无效用户状态。
- 编辑权限依据 `/api/users/me` 返回的 `perms` 做按钮/控件可见性；最终提交由 API 授权。无 `user:update:nickname` 时昵称只读，email/profile 的契约允许更新部分照常可用。
- 保存和头像上传各自防止重复提交；失败保留用户输入；头像上传成功后更新预览并释放本地 Object URL。
- 公告正文使用 Markdown 渲染。渲染器禁用原始 HTML，输出还需经 DOMPurify 按 HTML 标签/属性白名单清理；链接采用安全协议，外链使用 `noopener noreferrer`；图片只渲染本站公告上传资源路径 `/api/uploads/site/<filename>`，其他远程/协议相对图片不加载。禁止未经清理直接 `v-html`。

## 5. 安全与隐私边界

- `User` 公开视图只消费 `PublicUserProfileDto`；禁止使用 `/api/users/me` 或当前会话 store 作为其公开资料来源。
- Profile 编辑 DTO 仅包含字段白名单；不得将当前对象展开后整体 PUT，不暴露不可修改/私有属性。
- 头像接受图片 MIME 提示仅作客户端友好检查，拒绝明显不符/超大文件；服务器仍负责魔数、字节上限、UUID 名和路径安全。错误提示不泄漏服务器路径。
- 公告/个人 signature 为不可信文本；禁止原样 `v-html`。外链须安全 `rel`，图片仅显示允许类别的 API URL。
- 页面权限控制不替代服务端授权；不得从旧项目 Role enum 推断 Rhenium 权限。

## 6. 验收用例

- Home：成功显示最多 5 条真实公告并保留置顶顺序；空公告、网络失败/重试、日期显示及图片加载失败；首页欢迎图、公告区、页脚顺序与旧版基线一致。
- Notice：从首页/历史列表打开正确详情；历史列表切换并同步 URL；列表/详情分别 loading/空/失败/404；正文 XSS payload 作为文本安全呈现；右侧栏在窄视口按旧信息顺序折叠在正文之后。
- User：匿名公开访问；正确字段、角色和统计；验证公开响应/UI 中没有 email/student_no/password_initialized；不存在/无效 id；本人身份仍以只读公共视图呈现，编辑入口转到 Profile。
- Profile：访客登录回跳；完整资料只由 Me API 加载；昵称有权/无权两种情况；email/profile 字段更新和失败保留；头像有效/过大/错误类型/接口失败/成功刷新；重复保存只发一个请求。
- Ranking：分页边界、空/加载/失败，点击用户名进入公开 Profile，列值严格来自契约，不按客户端二次重排。
- 全部页面：1440/1024/768/390px 布局对照旧版；键盘导航/焦点；未登录/会话恢复异常；无水平溢出。
- 浏览器测试与单元测试用隔离 API mocks；不伪称覆盖真实存储、OpenAPI 服务端响应或 sanitizer 生产安全。

## 7. 验证命令

- `frontend/`：`pnpm fmt`、`pnpm check`、`pnpm exec tsc --noEmit`、`pnpm test`、`pnpm build`、`PLAYWRIGHT_CHANNEL=chrome pnpm test:e2e`。
- 仓库根：`make verify-contracts`、`pnpm exec openspec validate --all --strict`、`git diff --check`。
- 逐项检查路由表/API 表与 registry 的实际覆盖，确认生成契约未被写改。

## 8. 待确认项

1. 用户批准纳入首页、公告详情、公开用户资料、个人资料/头像、排行榜这 5 个页面；Security 复用 V02 `/change-password`，Appearance 复用顶部栏开关，不重复造页。
2. 旧首页欢迎图区域如缺少合适图片，用户已确认保留空白，保持旧版尺寸/位置，不放占位文字。
3. 用户已同意缺失图片留白。公告作者字段缺失、公共配置 DTO 当前无可显示字段，按契约不展示作者/配置，不伪造数据。
4. 用户已明确要求公告正文使用 Markdown。实施采用 `markdown-it`（禁原始 HTML）和 DOMPurify 白名单清理，不直接插入未经清理的 HTML；图片仅允许本站上传资源。已确认。
5. 个人资料白名单、用户名只读、密码走 V02 改密、公开用户页只读、头像使用现有验证上传接口均为批准范围。
