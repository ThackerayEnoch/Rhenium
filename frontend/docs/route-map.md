# B00 · 路由与页面注册清单

以下为 B01 起分批注册的目标，不代表当前应用已实现。`PageId` 在所有主题中一致。`/admin` 跳转到有权访问的仪表盘或首个可访问管理页，无可用权限则进入 `/forbidden`。全局异常边界由主题提供回退视图，无独立 URL。`*` 最后匹配。静态的 `new` 优先于动态 ID。新站根路径部署，不注册历史别名。

列表筛选与分页写入查询串，使用契约字段名。题库和竞赛使用 `page`、`page_size`，提交与日志按各自 `cursor`、`size` 和 `next_cursor` 处理，变更筛选清空游标。竞赛 `seq` 对应 `display_seq`，字母只作展示。复制竞赛使用 `/admin/contests/new?copyFrom=…`，读取可见字段后按创建契约提交。登录回跳仅接受站内地址。

| 批次 | PageId                 | 新 URL                                          | 访问条件                | 功能                                                  |
| ---- | ---------------------- | ----------------------------------------------- | ----------------------- | ----------------------------------------------------- |
| B01  | `Forbidden`            | `/forbidden`                                    | 公开                    | 拒绝提示、返回与重新登录                              |
| B01  | `NotFound`             | `*`                                             | 公开                    | 未知地址回首页                                        |
| B02  | `Login`                | `/login`                                        | 访客                    | 登录、说明弹窗、回跳，旧站登录见G03                   |
| B02  | `Register`             | `/register`                                     | 开放注册                | 注册及关闭提示                                        |
| B02  | `ChangePassword`       | `/change-password`                              | 登录                    | 根据初始化状态选择首次或普通改密                      |
| B03  | `Home`                 | `/`                                             | 公开                    | 欢迎图、公告、页脚、公共配置                          |
| B03  | `Notice`               | `/notices/:noticeId`                            | 公开                    | 公告正文、图片与返回                                  |
| B03  | `User`                 | `/users/:userId`                                | 公开                    | 资料、统计与本人编辑入口，移除私信                    |
| B03  | `Profile`              | `/settings/profile`                             | 本人                    | 资料、头像上传、昵称受权限限制                        |
| B03  | `Security`             | `/settings/security`                            | 本人                    | 普通改密入口，复用改密业务                            |
| B03  | `Appearance`           | `/settings/appearance`                          | 全部                    | 明暗、预览与偏好，见G02                               |
| B03  | `Ranking`              | `/ranking`                                      | 公开                    | 用户排名与分页                                        |
| B04  | `Problems`             | `/problems`                                     | 可选登录                | 搜索、标签、分页、随机题、通过率，见G04               |
| B04  | `Problem`              | `/problems/:problemId`                          | 资源可见                | 题面、限制、公式、样例、复制、统计，B05接入编辑和提交 |
| B05  | `Submissions`          | `/submissions`                                  | 可选登录                | 游标分页、筛选、刷新、查看详情                        |
| B05  | `Submission`           | `/submissions/:submissionId`                    | 资源可见                | 状态、编译错误、测试点、代码可见性                    |
| B06  | `Contests`             | `/contests`                                     | 可选登录                | 竞赛检索、阶段、准入、已加入筛选                      |
| B06  | `Contest`              | `/contests/:contestId`                          | 赛场准入                | 介绍、进度、加入弹窗、口令与限制提示                  |
| B06  | `ContestProblems`      | `/contests/:contestId/problems`                 | 赛场准入                | 题序、进度、提交统计                                  |
| B06  | `ContestProblem`       | `/contests/:contestId/problems/:seq`            | 赛场准入                | 赛题、限制、编辑提交，记录真实problem_id              |
| B06  | `ContestSubmissions`   | `/contests/:contestId/submissions`              | 赛场准入                | 复用提交业务，固定contest_id                          |
| B06  | `ContestRank`          | `/contests/:contestId/rank`                     | 赛场准入                | 排名、定位本人、刷新，导出见G07                       |
| B06  | `ContestAnnouncements` | `/contests/:contestId/announcements`            | 赛场准入                | 公告更新，发布移至管理端                              |
| B06  | `Clarifications`       | `/contests/:contestId/clarifications`           | 登录及准入              | 按状态和题序筛选、提问、未读                          |
| B06  | `Clarification`        | `/contests/:contestId/clarifications/:threadId` | 会话可见                | 查看、回复、刷新                                      |
| B07  | `Issues`               | `/issues`                                       | 可选登录                | 列表、标签、优先级、状态、我的反馈                    |
| B07  | `NewIssue`             | `/issues/new`                                   | 登录                    | 新建、图片上传与预览                                  |
| B07  | `Issue`                | `/issues/:issueId`                              | 资源授权                | 详情、评论、编辑、隐藏、重新打开、管理删除            |
| B08  | `Dashboard`            | `/admin/dashboard`                              | 管理权限                | 管理概览，B11接入监控明细                             |
| B08  | `Users`                | `/admin/users`                                  | 用户权限                | 搜索、创建、改昵称、重置密码、到期、启停、分配角色    |
| B08  | `UserImport`           | `/admin/users/import`                           | USER_CREATE             | 解析、预览、移除、导入、生成结果，见G06               |
| B08  | `IpStrategies`         | `/admin/users/ip-strategies`                    | IP权限                  | 按用户读取、编辑、启停策略及过期时间                  |
| B08  | `OnlineUsers`          | `/admin/users/online`                           | 在线权限                | 在线列表、刷新与下线确认                              |
| B08  | `LoginLogs`            | `/admin/users/login-logs`                       | LOGIN_LOG_VIEW          | 用户/IP/成功筛选、统计、当前结果导出                  |
| B08  | `Roles`                | `/admin/roles`                                  | 角色权限                | 成员查询、授权、角色分配                              |
| B08  | `Permissions`          | `/admin/permissions`                            | PERM_VIEW               | 权限目录只读，旧编辑见G08                             |
| B09  | `AdminProblems`        | `/admin/problems`                               | PROBLEM_VIEW_ALL        | 查询、可见性、标签、判题模式及编辑入口                |
| B09  | `NewProblem`           | `/admin/problems/new`                           | PROBLEM_CREATE          | 新建、题面预览、标签、语言、图片                      |
| B09  | `EditProblem`          | `/admin/problems/:problemId/edit`               | 题目权限                | 编辑题面、限制、共享、判题配置、编译反馈              |
| B09  | `Testcases`            | `/admin/problems/:problemId/testcases`          | PROBLEM_TESTCASE_MANAGE | 列表、预览、增改删、批量选择、ZIP、文件替换、下载导出 |
| B09  | `Tags`                 | `/admin/tags`                                   | TAG_MANAGE              | 搜索、增改删和确认                                    |
| B09  | `Rejudge`              | `/admin/rejudge`                                | JUDGE_REJUDGE           | 提交、题目、竞赛、赛题四种范围及失败数                |
| B10  | `AdminContests`        | `/admin/contests`                               | 竞赛管理                | 筛选、可见性、编辑、复制及统计入口                    |
| B10  | `NewContest`           | `/admin/contests/new`                           | CONTEST_CREATE          | 选题弹窗、排序、图片、复制为新竞赛                    |
| B10  | `EditContest`          | `/admin/contests/:contestId/edit`               | 竞赛管理                | 设置准入、时间、可见性、赛题及限制覆写                |
| B10  | `Participants`         | `/admin/contests/:contestId/participants`       | 竞赛管理                | 用户解析、查看、添加与移除                            |
| B10  | `Collaborators`        | `/admin/contests/:contestId/collaborators`      | 竞赛管理                | 读取、解析与替换协作者                                |
| B10  | `AdminAnnouncements`   | `/admin/contests/:contestId/announcements`      | 竞赛管理                | 公告列表、新建、修改、删除                            |
| B10  | `AdminClarifications`  | `/admin/contests/:contestId/clarifications`     | 答疑管理                | 全场会话、回复、关闭与未读                            |
| B10  | `ContestStatistics`    | `/admin/contests/:contestId/statistics`         | 竞赛管理                | 概览、分题统计与结果分布                              |
| B11  | `AdminNotices`         | `/admin/notices`                                | 公告权限                | 检索、新建、置顶、显隐、修改、删除、图片上传          |
| B11  | `SystemSettings`       | `/admin/settings`                               | 配置权限                | 配置查询、编辑、资源和刷新                            |
| B11  | `Monitor`              | `/admin/monitor`                                | MONITOR_VIEW            | 运行概览与刷新                                        |
| B11  | `SystemHealth`         | `/admin/monitor/system`                         | MONITOR_VIEW            | 系统指标                                              |
| B11  | `StuckSubmissions`     | `/admin/monitor/stuck-submissions`              | MONITOR_VIEW            | 阈值及条数筛选，关联重判另验权                        |
| B11  | `Errors`               | `/admin/monitor/errors`                         | 监控权限                | 筛选、游标分页、批量处理                              |
| B11  | `Error`                | `/admin/monitor/errors/:errorId`                | 监控权限                | 异常详情与处理                                        |
| B11  | `OperationLogs`        | `/admin/monitor/operation-logs`                 | MONITOR_VIEW            | 审计筛选与游标分页                                    |
