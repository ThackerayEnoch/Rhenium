# Proposal

## Why

现有 Classic 管理仪表盘沿用旧站布局，空指标位置挤占真实告警、判题和比赛信息。Q5 已确定建设系统设置，运营人员需要按权限管理站点内容和自助操作入口，并使开关对直接 API 调用生效。

## What Changes

- **#6–7 仪表盘**。保留 `/admin/dashboard`、`monitor:view` 与只读诊断。移除远程判题项和无数据来源的旧布局占位。重排关键数字、趋势分布、活跃比赛及系统健康，保留自管判题、队列、错误与操作日志，提供独立状态和重试。先同步 V08D 主规格，`refine-classic-operations` 的仪表盘和卡住提交只读列表由 B4 一次交付。
- **#26 系统设置**。新增 Classic 管理菜单、站点基础、首页 Banner、注册、功能开关四个分组子路由。复用系统配置权限、存储、图片上传和审计。接通登录后站点名称及 Banner，登录前注册策略只提供两个布尔值，登录后提供四项功能状态。
- 在头像上传、个人资料修改、练习与赛内新提交、普通工单写入与上传的服务入口执行策略。保留现有授权、管理路径、登录和改密。反馈关闭时保留有权管理者对已有工单的文字处置，所有角色停止上传新工单附件，历史附件沿用原读取权限。禁用拒绝使用可识别的业务错误，前端保留草稿并给出提示。
- **BREAKING（管理配置写入）**。按 Owner e909，四个受管键的 PUT 从切换起要求合法且当前的 `expected_revision`，旧工具同步升级。缺版本的旧请求直接返回 400。GET 要求 `system_config:view`，PUT 要求 `system_config:update` 与版本，页面编辑要求双权限。切换前清点调用者，需自主取版本的身份经显式审批取得双权限，否则暂停相关写入。
- 范围之外包括公告改版、反馈筛选、排名导出、远程 Virtual Judge 接入、监控新增采集、判题协议、队列拓扑、生产部署和其他配置的通用管理编辑器。

## Capabilities

### New Capabilities

- `classic-system-settings`。Classic 系统设置页面、权限与运行期提示。

### Modified Capabilities

- `classic-admin-dashboard`。沿用 V08D 活跃 Change 的精确能力名。先同步 V08D 基线，再合入本 delta。
- `monitor-observability`。明确当前概览的本地日与滚动趋势两个时间窗口，补充现有降级语义。
- `system-configuration`。有效策略读取、受管设置版本、权限和审计。
- `user-auth-lifecycle`。登录前最小注册策略和个人资料写入开关。
- `media-uploads`。自助头像及工单上传开关。
- `submission-lifecycle`。统一拦截练习与比赛的新提交。
- `issue-tracker`。明确反馈关闭时的自助入口和管理边界。

## Impact

Classic 的 AdminLayout、PageId、导航与监控/设置功能层接入现有生成契约。后端影响 API 路由与注解、`rhenium-user` 配置/用户与工单服务、`rhenium-submission` 新建入口，以及 `system_config` 的向前迁移。增加两个窄范围策略查询路径，生成契约基线 91 路径、112 操作，实施目标 93 路径、114 操作，监控仍为 8 个操作。Level 3 方案需 GPT6.3 独审及 Owner 人工批准，实施另派。
