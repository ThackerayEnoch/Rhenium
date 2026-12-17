# Unit B1 独立审计：`rhenium-api` 应用装配、HTTP 治理、OpenAPI 与编译代理

## 结论先行

**`FINAL_CHANGES_REQUESTED` · Unit B1 · 第 1 轮。**

本轮确认 **1 项 P1、2 项 P2**。P1 是编译代理读取 Judger 响应时没有响应体上限；在内部服务失控、被错误路由或被替换时，API 会把任意大的 HTTP body 交给 `reqwest::Response::json`，绕过普通请求体限制，可能造成 API 内存/CPU 压力。另有两项 P2：代理来源信任配置仍是布尔而非可信代理边界，以及未将编译代理的响应大小/内容长度约束固化为测试。

A3-独审-01（`AuthSession` 导出到 OpenAPI/TS）在 B1 中再次确认，但不重复计数；它仍是跨单元阻塞项。

## 审计头与版本

- 项目 / 单元：`backend-full-audit` / Unit B1。
- 仓库：`/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`。
- 基线与待审版本：`master @ d408302feb429ae2f17a086308963c83c4556fef`。
- 工作区：`## master...origin/master`，干净。
- B1 快照摘要：`0dc876d877193efaf0343bbe6ab1c9983d9da5f536b649319895909100f4948e`，审计期间未改变。
- 范围：`backend/apps/rhenium-api`、`contracts` 指定文件；按需核查业务路由工厂、`rhenium-judger/src/http.rs`、生产/开发 Nginx、契约校验脚本。
- 本轮只读；未修改代码、契约、OpenSpec 或生成物。

## 阻塞问题

### B1-独审-01 · P1 · 编译代理没有限制上游响应体大小

- **依据与位置**｜`backend/apps/rhenium-api/src/checker_compile.rs:38–52,81–115`。客户端设置了 connect/request timeout 和并发 `Semaphore(8)`，但 200 响应直接执行 `response.json::<ApiResponse<CompileCheckerResponse>>()`，没有 `Content-Length` 上限、流式读取上限或 `to_bytes` 上限。
- **触发路径**｜经过 authenticated + `problem:update` 的 `/api/admin/problems/compile-spj` 或 `/compile-interactive` 请求，API 发起带内部 token 的 Judger 请求；只要上游返回 HTTP 200 和超大 JSON body，`reqwest` 会在 `.json()` 内读取完整 body 后才反序列化。上游异常、服务被错误路由到不受控 HTTP 服务、或内部服务被攻破时，单请求即可分配远超编译请求本身 64 KiB code 限额的数据。
- **影响**｜编译代理是 API 的内部网络边界。8 个并发请求叠加未限制 response body，可能造成内存、解析 CPU 和连接资源耗尽；当前普通 API body limit 只保护入站请求，不保护内部上游响应。代码审查确定该路径，未进行大 body 负载压测。
- **修正目标**｜编译代理只接受预先定义的小型 `ApiResponse<CompileCheckerResponse>`，响应 body 必须在读取前后都受限，超限转为脱敏的 `ServiceUnavailable`，不得将上游正文回传客户端。
- **参考改进方案**｜在 `checker_compile.rs` 增加响应读取辅助函数：先检查 `content_length()` 不超过固定上限（例如 256 KiB，必须覆盖 16 KiB compile_output 加 JSON envelope），再使用 `response.bytes()`/流式 chunk 累积并在每块后拒绝超过上限；只对限定字节切片反序列化。更优是使用 `http_body_util::Limited` 或项目已有的 bounded body 工具。对 `413`、读流中断、JSON 失败统一返回 `unavailable()`，日志只记 path/status/timeout，不记录上游原文。该上限应独立于普通 JSON 入站和图片/测试数据上传上限。
- **关闭条件**｜回环代理测试覆盖：正常小 envelope 通过；`Content-Length` 超限、chunked body 超限、半路断流、非法 JSON、上游 5xx/401/404 均返回固定 `503 SERVICE_UNAVAILABLE` 和通用消息；客户端响应体不会包含上游私密文本。测试实际确认 body 读取没有超过配置上限；保留现有 35 项测试及回环代理测试。

## 非阻塞问题

### B1-独审-02 · P2 · Trusted Proxy 只有全局布尔开关，没有可信代理边界

- **依据与位置**｜`backend/apps/rhenium-api/src/http.rs:214–236`、`backend/crates/rhenium-infra/src/config.rs:8–40`、`config/api.example.toml:13–17`。当 `trust_proxy_headers=true` 时应用接受请求中的 `X-Real-IP`，否则取 XFF 第一个值；没有 trusted proxy CIDR 或 peer 校验。
- **现状与边界**｜生产 Compose 只暴露 Nginx，Nginx 对生产 API 路由设置 `X-Real-IP $remote_addr`，所以本轮不把先前类似观察升级为线上 P1；`rhenium-api` 入口的部署拓扑是安全前提。开发环境默认 loopback 绑定，但 API 容器仍可在内部网络被其他容器访问。该布尔开关一旦在错误网络拓扑或直连暴露时打开，客户端可伪造 IP，影响登录 IP 限流、IP 白名单和操作日志。
- **参考改进方案**｜将 `trust_proxy_headers` 升级为可信代理 CIDR/单跳配置，只有 `ConnectInfo.peer_addr` 位于可信范围时才解析代理头；从右向左按可信链取真实地址，或在 Nginx 中覆盖单值 XFF 并使用 peer 约束。开发默认关闭，生产由部署明确配置。保留当前 `X-Real-IP` 优先级测试，但增加不可信 peer 的伪造测试。
- **关闭条件**｜可信代理请求能得到真实客户端地址；直连/非可信 peer 携带任意 X-Real-IP/XFF 仍使用 peer IP；多值 XFF、空值、非法值和无 ConnectInfo 都有明确测试。

### B1-独审-03 · P2 · 编译代理缺少响应边界永久测试

- **依据与位置**｜`checker_compile.rs:81–115`；现有 `router_tests.rs:371–484` 覆盖正常两条路径、上游 400/401/5xx/ malformed/missing data 的脱敏和状态映射，但没有超大 `Content-Length`、chunked 超限或中断响应。
- **参考改进方案**｜与 B1-独审-01 同步增加一个可配置上游 body 测试服务器，先覆盖 `Content-Length` 超限，再覆盖无长度 chunked body；断言上游 private marker 不出现在 API body、日志和错误消息中。不要只检查最终状态码，因为无上限读取仍可能在返回前耗尽资源。
- **关闭条件**｜代理 body 上限辅助函数有独立边界单测，HTTP 代理集成测试真正消费受限 body，且测试能在旧实现上失败。

## 已复核并不重复计数的问题

### A3-独审-01 · P1 · `AuthSession` 出现在公开契约

- `backend/apps/rhenium-api/src/openapi.rs:190` 仍注册 `AuthSession`，`contracts/openapi.json` 和 `contracts/ts/AuthSession.ts` 仍存在。该问题已由 Unit A3 编号并交回，本报告仅确认它会被 B1 的 OpenAPI 生成路径持续带出，不新编号。

## 已核验项目

### 应用装配与启动

- `main.rs:43–70` 顺序加载配置、创建存储根目录、连接 PostgreSQL/Redis/RabbitMQ、执行 bootstrap admin，再创建日志 worker、状态和路由，最后绑定 HTTP listener；依赖失败在监听前返回。`main.rs:110–127` 停止 judge.result consumer、等待 error-log drain、关闭 pool。
- `connect_dependencies` 对 PG 先 connect+ping，Redis connect+ping，MQ connect；本轮只做静态追踪，未连接真实三项基础设施。
- 五层 RouteTiers 结构清晰：public、optional_auth、authenticated、专用 authenticated uploads/testcase uploads、admin_monitor。普通 JSON 使用 `http.max_body_bytes`，图片/测试数据层使用存储上限加 256 KiB overhead；外层治理不再添加统一 body limit，符合专用上传层隔离设计。
- Admin monitor 在 authenticated 之后加 `monitor:view`；其他 admin route 工厂在各自 route layer 中声明具体权限。现有 `router_tests` 对代表性路由和 OpenAPI security 做了矩阵断言。
- graceful shutdown 先停止 HTTP serve，再通知/等待结果消费者，随后 drain error log。消费者 panic/Join 错误由其自身 consumer wrapper/主流程记录；本轮未进行真实信号注入。

### HTTP 治理

- `http.rs:88–133` CORS 仅对白名单 Origin，明确 methods/headers，允许 credentials，禁止 `*`；默认空名单即同源。测试覆盖 origin 限制、request-id、413 和 408 包络。
- `governance_middleware` 将 request-id、RequestContext、task-local trace、timeout、413 改写、内部诊断入队、metrics 记账统一收口。内部 500 body 使用通用消息；诊断扩展在记录函数中移除，不进入客户端响应。
- 当前 proxy header 处理与 A2 报告撤回后的部署判断一致：生产 Nginx 设置 X-Real-IP，API 优先取它；B1-独审-02 作为硬化建议，不阻塞本轮核心验收。
- `timeout_response` HTTP 408 搭配 `SERVICE_UNAVAILABLE` code，设计文档明确这样约定；现有测试与实现一致。本轮不将其作为问题。

### OpenAPI、路由和契约

- `openapi.rs` 汇总实际业务 handler annotations；router tests 核对 public/optional/protected operations 的 security alternatives、旧 ping 路由缺失、JudgeTaskMessage/Value 缺失及 schema refs。
- 通过临时副本运行 `gen_openapi --out /tmp/.../openapi.json`，生成结果与 `contracts/openapi.json` 字节一致；生成测试 4/4 通过。JSON 静态检查得到 89 path、110 operations，operationId 无重复；11 个无 security 的 operation 属于预期 public routes（auth login/register/logout、languages、public notices/system/tags/uploads/profile）。
- OpenAPI 仍含 A3 已记录的 `AuthSession`，没有发现 `InternalJudgeTask`/`InternalJudgeResult`/`JudgeTaskMessage` 误入其他 schema。
- 契约只读校验在主工作区不能运行，因为 Cargo target 位于只读路径；临时副本的生成 OpenAPI 比对通过。未运行会改写契约的 `make sync-contracts`。

### 编译代理

- `checker_compile.rs:150–163` 通过 `admin_routes` route layer 要求 `problem:update`；实际 API tier 先要求认证。两跳 token 未配置返回 `ServiceUnavailable`，空/非法 code/language 返回 `ValidationFailed`。
- 客户端使用 no-proxy、禁重定向、connect timeout 2s、总 timeout 35s、并发 8；内部 header 设置 sensitive；上游非 200 的原文不回传，200 response envelope 只取 data。已有回环测试在获得允许后通过。
- 额外风险仅是 B1-独审-01 的 body 无界读取。

## 验证记录

### 亲自执行

1. 固定版本：`git status --short --branch` 为 `## master...origin/master`，HEAD `d408302feb429ae2f17a086308963c83c4556fef`；B1 内容摘要 `0dc876d877193efaf0343bbe6ab1c9983d9da5f536b649319895909100f4948e`。
2. 主工作区 `make fmt-check` 通过。主工作区 cargo 测试/契约校验受 `backend/target` 只读限制，不能作为失败代码证据。
3. 隔离副本（排除 target 并补齐 db）运行 API Clippy：exit 0；API 测试 35/36 直接通过，唯一失败是回环编译代理测试因沙箱禁止绑定 127.0.0.1。单独获得回环权限后重跑该测试通过，因此本轮 API 测试总结果 36/36；gen_openapi 4/4，输出与 contracts/openapi.json 完全一致。
4. 未实现/运行新增大响应测试；B1-独审-01 为静态确认，需返修后补测。未运行真实全栈 live_e2e、真实浏览器/Nginx 跨站 Cookie、真实 Redis/MQ/PG。

## 交还 Neon

请按 `B1-独审-01` 组织编译代理响应体限制返修，按 `B1-独审-02/03` 作为非阻塞硬化和永久测试补齐；A3-独审-01 继续由 A3/契约整改统一处理。受影响代码和测试初审通过后带新快照重新提交 B1 终审。本报告不批准归档、提交或发布。
