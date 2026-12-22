# 安全与测试

## 访问策略与数据边界

- 路由显式区分公开、可选登录、登录和策略保护。按访问级别在 `rhenium-api` 挂载 `optional_auth`、`authenticated`、`admin_monitor`。一般管理路由在 `authenticated` 上叠加 `require_permission_middleware` 或 `require_permission_prefix_middleware`。业务层按需用 `PolicyGuard` 校验资源归属与角色层级，不得跳过授权。逐项核对 [OpenAPI 与运行时](database-and-api.md)。
- 内部服务独立鉴权。Cookie 凭据须显式评估 SameSite、Secure、HttpOnly 和 CSRF，不能照搬 Bearer 假设。避免泄漏内部错误、令牌、密钥、判题源码、测试数据或文件系统路径。所有文件读写（含上传）必须防止 `..` 穿越及符号链接越界。

## 判题与发布边界

- 依据 [ADR-0002](../adr/0002-go-judge-privileged-defense-in-depth-and-toolchain-image.md) 和[隔离审查记录](../audit/go-judge-isolation-review.md)。记录中的主机构建和六项隔离测试仅支持自托管、教学和受控竞赛的有条件结论。公网高对抗提交禁止同机部署，必须使用独立判题 VM 或主机。未完成对应环境的威胁模型审阅和隔离验证，不得批准生产执行不受信任代码。
- [开发环境](../../deploy/compose.dev.yml)与[基础设施](../../deploy/compose.infra.yml)的 5050 端口默认绑定 `127.0.0.1`，核对 `DEV_BIND_HOST` 实际覆盖值。[生产环境](../../deploy/compose.prod.yml)的 go-judge 仅加入 `internal_judge_net`，不发布宿主端口、不挂载测试数据。保留 ADR 的 `privileged: true` 风险说明，核对 `ES_NO_FALLBACK=true`、`ES_AUTH_TOKEN`、`ES_FILE_TIMEOUT=1h` 和强随机密钥。
- API 编译代理要求 `problem:update`。判题器 `/internal/compile-*` 以常量时间比较 `X-Internal-Token`，未配置时拒绝请求。`HttpGoJudgeClient` 用 `GO_JUDGE_TOKEN` 发送 Bearer 认证。每次相关变更都重新核对两跳及其测试。
- [Dockerfile 目录](../../deploy/docker/)中 `api`、`judger`、`frontend-dev`、`web` 的镜像构建须各自取得主机验证证据。不能从 go-judge 的构建、容器健康、内部网络或 CI 通过推断整套应用可发布。
- 发布审阅按[判题审查清单](../../.agents/skills/rhenium-security-judge-review/SKILL.md)记录适用环境、主机与内核边界、隔离验证、资源限制、日志脱敏和残余风险。未经负责人明确批准不得更改 Compose 或给予发布例外。

## 测试要求

- 纯领域规则用单元测试。权限判定、ACM 罚时与排序、重判校准、IP CIDR 校验、结果回写幂等和缓存键逻辑变更必须附对应单元测试。
- 路由与中间件覆盖 HTTP 状态、错误映射、响应封装、认证授权与挂载。数据库集成测试覆盖事务边界、CAS、幂等和缓存失效。前端验证用户可见流程。判题执行的对抗性验证须在隔离环境完成。
- 报告未覆盖场景。编译、类型检查和生成绑定测试通过不能证明业务行为或隔离安全。Rust 测试位置见 [Rust 规范](rust.md)。

## Amendment (2026-12-22)

- 本段更新上文的 go-judge 文件缓存运行参数。核对容器内磁盘目录 `ES_DIR=/var/lib/go-judge`（权限 `0700`）、`ES_FILE_TIMEOUT`（默认 `10m`，最短 `61s`）、`ES_PARALLELISM` 和 `GOMEMLIMIT`。Compose 通过 `GO_JUDGE_FILE_TIMEOUT` 向沙箱和判题器传递同一配置，值须带 `s`、`m` 或 `h` 单位，例如 `600s`。只有独立运行的原生判题器接受裸整数秒。
- 开发和 infra 默认 `mem_limit=2g`、沙箱并行数 `4`、`GOMEMLIMIT=1536MiB`。infra 搭配原生判题器时，两端文件有效期须一致，`JUDGER_MAX_CONCURRENCY` 不得超过沙箱并行数。开发环境重建前渲染现有 `.env`，检查是否仍覆盖为 `1h` 或并发数 `8`。生产默认 `4g`、并发数 `8`、`3GiB`，上线前使用专用环境文件渲染，迁移旧限制覆盖到 `GO_JUDGE_PROD_*` 和 `JUDGER_PROD_MAX_CONCURRENCY`，并保留内部网络和隔离要求。
- 高内存题要求容器硬上限 `mem_limit` 大于活跃并发数乘以单任务峰值内存再加运行余量，Java 须计入内存补偿。即使并发为一，`2g` 也无法容纳实际分配 `2048 MiB` 的任务及额外开销。提高容器预算的同时按 Go 运行时所需内存调整软上限 `GOMEMLIMIT`，在容器硬上限内为沙箱进程保留空间。
- 只有独立环境完成磁盘文件存储验证和 3,000 条已知通过提交的批量重判，才可确认相应 OOM 修复。重判需逐条核对新版本、Accepted 和三条测试点记录，并确认 OOM 次数、重启次数均为零且文件目录在完成后 60 秒内降至 32 MiB 或以下。
