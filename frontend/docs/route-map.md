> **V00 核对结果（2026-12-17）：** 本表已与旧 Vue 十个路由模块及迁移矩阵交叉核对。原 B 批次已按新方案映射为 V 批次；V00 是盘点/文档批，不是页面。旧 Vue `/app`/VPN 前缀不兼容，Rhenium 从 `/` 提供服务。下表是目标路由，不代表当前 React/Vue 页面已实现。

# V00 · 目标路由与页面注册清单

以下为 Vue 重构的统一路由基线，共 58 个唯一 `PageId`；具体实现进度见 [progress.md](progress.md)，当前 V01/V02 已交付路由以 classic registry 为准。迁移矩阵中额外的「待补」「裁剪」为处理状态，不是页面。`PageId` 在所有主题中一致。`/admin` 跳转到有权访问的仪表盘或首个可访问管理页，无可用权限则进入 `/forbidden`。全局异常边界由主题提供回退视图，无独立 URL。`*` 最后匹配。静态的 `new` 优先于动态 ID。新站根路径部署，不注册历史别名。

访问条件列是页面入口概览，不替代 API 的逐操作授权、资源可见性和竞赛阶段检查；按钮/数据必须服从服务端响应。列表筛选与分页写入查询串，使用契约字段名。题库和竞赛使用 `page`、`page_size`，提交与日志按各自 `cursor`、`size` 和 `next_cursor` 处理，变更筛选清空游标。竞赛 `seq` 对应 `display_seq`，字母只作展示。复制竞赛使用 `/admin/contests/new?copyFrom=…`，读取可见字段后按创建契约提交。登录回跳仅接受站内地址。登出是全局用户菜单动作（A57），不单独占用 PageId。V02 登录、注册和改密路由已由 classic 注册；访客访问受限页面时会跳转登录，状态未能确认时不会渲染受限页面。

| 批次 | PageId                 | 新 URL                                          | 访问条件                                                        | 功能                                                  |
| ---- | ---------------------- | ----------------------------------------------- | --------------------------------------------------------------- | ----------------------------------------------------- |
| V01  | `Forbidden`            | `/forbidden`                                    | 公开                                                            | 拒绝提示、返回与重新登录                              |
| V01  | `NotFound`             | `*`                                             | 公开                                                            | 未知地址回首页                                        |
| V02  | `Login`                | `/login`                                        | 访客                                                            | 登录、说明弹窗、回跳，旧站登录见G03                   |
| V02  | `Register`             | `/register`                                     | 开放注册                                                        | 注册及关闭提示                                        |
| V02  | `ChangePassword`       | `/change-password`                              | 登录                                                            | 根据初始化状态选择首次或普通改密                      |
| V03  | `Home`                 | `/`                                             | 公开                                                            | 欢迎图、公告、页脚、公共配置                          |
| V03  | `Notice`               | `/notices/:noticeId`                            | 公开                                                            | 公告正文、图片与返回                                  |
| V03  | `User`                 | `/users/:userId`                                | 公开                                                            | 资料、统计与本人编辑入口，移除私信                    |
| V03  | `Profile`              | `/settings/profile`                             | 本人                                                            | 资料、头像上传、昵称受权限限制                        |
| V03  | `Security`             | `/settings/security`                            | 本人                                                            | 普通改密入口，复用改密业务                            |
| V03  | `Appearance`           | `/settings/appearance`                          | 全部                                                            | classic 本地明暗选择，不含主题预览/账户同步，见G02    |
| V03  | `Ranking`              | `/ranking`                                      | 公开                                                            | 用户排名与分页                                        |
| V04  | `Problems`             | `/problems`                                     | 可选登录                                                        | 搜索、标签、分页、随机题、通过率，见G04               |
| V04  | `Problem`              | `/problems/:problemId`                          | 资源可见                                                        | 题面、限制、公式、样例、复制、统计，V05接入编辑和提交 |
| V05  | `Submissions`          | `/submissions`                                  | 可选登录                                                        | 游标分页、筛选、刷新、查看详情                        |
| V05  | `Submission`           | `/submissions/:submissionId`                    | 资源可见                                                        | 状态、编译错误、测试点、代码可见性                    |
| V06  | `Contests`             | `/contests`                                     | 可选登录                                                        | 竞赛检索、阶段、准入、已加入筛选                      |
| V06  | `Contest`              | `/contests/:contestId`                          | 赛场准入                                                        | 介绍、进度、加入弹窗、口令与限制提示                  |
| V06  | `ContestProblems`      | `/contests/:contestId/problems`                 | 赛场准入                                                        | 题序、进度、提交统计                                  |
| V06  | `ContestProblem`       | `/contests/:contestId/problems/:seq`            | 赛场准入                                                        | 赛题、限制、编辑提交，记录真实problem_id              |
| V06  | `ContestSubmissions`   | `/contests/:contestId/submissions`              | 赛场准入                                                        | 复用提交业务，固定contest_id                          |
| V06  | `ContestRank`          | `/contests/:contestId/rank`                     | 赛场准入                                                        | 排名、定位本人、刷新，导出见G07                       |
| V06  | `ContestAnnouncements` | `/contests/:contestId/announcements`            | 赛场准入                                                        | 公告更新，发布移至管理端                              |
| V06  | `Clarifications`       | `/contests/:contestId/clarifications`           | 参赛者本人会话或竞赛工作人员                                    | 按状态和题序筛选、提问、未读                          |
| V06  | `Clarification`        | `/contests/:contestId/clarifications/:threadId` | 会话可见                                                        | 查看、回复、刷新                                      |
| V07  | `Issues`               | `/issues`                                       | 可选登录                                                        | 列表、标签、优先级、状态、我的反馈                    |
| V07  | `NewIssue`             | `/issues/new`                                   | 登录                                                            | 新建、图片上传与预览                                  |
| V07  | `Issue`                | `/issues/:issueId`                              | 资源授权                                                        | 详情、评论、编辑、隐藏、重新打开、管理删除            |
| V08  | `Dashboard`            | `/admin/dashboard`                              | `MONITOR_VIEW`                                                  | 管理概览，V08接入监控明细                             |
| V08  | `Users`                | `/admin/users`                                  | `USER_VIEW_ALL`；写操作分 `USER_CREATE/USER_UPDATE/ROLE_ASSIGN` | 搜索、创建、改昵称、重置密码、到期、启停、分配角色    |
| V08  | `UserImport`           | `/admin/users/import`                           | USER_CREATE                                                     | 解析、预览、移除、导入、生成结果，见G06               |
| V08  | `IpStrategies`         | `/admin/users/ip-strategies`                    | 查看 `WHITELIST_VIEW`；导入/修改 `WHITELIST_MANAGE`             | 按用户读取、编辑、启停策略及过期时间                  |
| V08  | `OnlineUsers`          | `/admin/users/online`                           | 查看 `ONLINE_VIEW`；下线 `ONLINE_DELETE`                        | 在线列表、刷新与下线确认                              |
| V08  | `LoginLogs`            | `/admin/users/login-logs`                       | LOGIN_LOG_VIEW                                                  | 用户/IP/成功筛选、统计、当前结果导出                  |
| V08  | `Roles`                | `/admin/roles`                                  | 查看 `ROLE_VIEW_ALL`；授权 `ROLE_UPDATE`；分配 `ROLE_ASSIGN`    | 成员查询、授权、角色分配                              |
| V08  | `Permissions`          | `/admin/permissions`                            | `PERM_VIEW`                                                     | 权限目录只读，旧编辑见G08                             |
| V08  | `AdminProblems`        | `/admin/problems`                               | `PROBLEM_VIEW_ALL`                                              | 查询、可见性、标签、判题模式及编辑入口                |
| V08  | `NewProblem`           | `/admin/problems/new`                           | PROBLEM_CREATE                                                  | 新建、题面预览、标签、语言、图片                      |
| V08  | `EditProblem`          | `/admin/problems/:problemId/edit`               | `PROBLEM_UPDATE` 按归属；全局编辑需 `PROBLEM_UPDATE_ALL`        | 编辑题面、限制、共享、判题配置、编译反馈              |
| V08  | `Testcases`            | `/admin/problems/:problemId/testcases`          | `PROBLEM_TESTCASE_MANAGE` 按归属；全局管理需 `...:manage:all`   | 列表、预览、增改删、批量选择、ZIP、文件替换、下载导出 |
| V08  | `Tags`                 | `/admin/tags`                                   | TAG_MANAGE                                                      | 搜索、增改删和确认                                    |
| V08  | `Rejudge`              | `/admin/rejudge`                                | JUDGE_REJUDGE                                                   | 提交、题目、竞赛、赛题四种范围及失败数                |
| V08  | `AdminContests`        | `/admin/contests`                               | `CONTEST_CREATE` / 有范围的管理与查看权限                       | 筛选、可见性、编辑、复制及统计入口                    |
| V08  | `NewContest`           | `/admin/contests/new`                           | `CONTEST_CREATE`                                                | 选题弹窗、排序、图片、复制为新竞赛                    |
| V08  | `EditContest`          | `/admin/contests/:contestId/edit`               | 创建者权限或协作者范围；核心字段受限                            | 设置准入、时间、可见性、赛题及限制覆写                |
| V08  | `Participants`         | `/admin/contests/:contestId/participants`       | 竞赛管理                                                        | 用户解析、查看、添加与移除                            |
| V08  | `Collaborators`        | `/admin/contests/:contestId/collaborators`      | 竞赛管理                                                        | 读取、解析与替换协作者                                |
| V08  | `AdminAnnouncements`   | `/admin/contests/:contestId/announcements`      | 竞赛管理                                                        | 公告列表、新建、修改、删除                            |
| V08  | `AdminClarifications`  | `/admin/contests/:contestId/clarifications`     | 答疑管理                                                        | 全场会话、回复、关闭与未读                            |
| V08  | `ContestStatistics`    | `/admin/contests/:contestId/statistics`         | 竞赛管理                                                        | 概览、分题统计与结果分布                              |
| V08  | `AdminNotices`         | `/admin/notices`                                | 列表 `NOTICE_VIEW`；写操作 `NOTICE_MANAGE`                      | 检索、新建、置顶、显隐、修改、删除、图片上传          |
| V08  | `SystemSettings`       | `/admin/settings`                               | 查看 `SYSTEM_CONFIG_VIEW`；写入 `SYSTEM_CONFIG_UPDATE`          | 配置查询、编辑、资源和刷新                            |
| V08  | `Monitor`              | `/admin/monitor`                                | MONITOR_VIEW                                                    | 运行概览与刷新                                        |
| V08  | `SystemHealth`         | `/admin/monitor/system`                         | MONITOR_VIEW                                                    | 系统指标                                              |
| V08  | `StuckSubmissions`     | `/admin/monitor/stuck-submissions`              | MONITOR_VIEW                                                    | 阈值及条数筛选，关联重判另验权                        |
| V08  | `Errors`               | `/admin/monitor/errors`                         | 查询 `MONITOR_VIEW`；处理 `MONITOR_MANAGE`                      | 筛选、游标分页、批量处理                              |
| V08  | `Error`                | `/admin/monitor/errors/:errorId`                | 查询 `MONITOR_VIEW`；处理 `MONITOR_MANAGE`                      | 异常详情与处理                                        |
| V08  | `OperationLogs`        | `/admin/monitor/operation-logs`                 | MONITOR_VIEW                                                    | 审计筛选与游标分页                                    |
