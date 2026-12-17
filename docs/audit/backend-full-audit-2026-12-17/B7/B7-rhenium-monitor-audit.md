# 代码终审 · Audit-B7 · 第 1 轮 · FINAL_CHANGES_REQUESTED

状态 | FINAL_CHANGES_REQUESTED | backend-full-audit | Audit-B7 | — | 第 1 轮 | Item 39

**结论｜本单元 0 P0、4 P1、2 P2。** 总览和异常列表能在一次响应内给出互相否定的数字；当地换日后可能沿用上一天的缓存；存储读取失败仍会被报告为健康。20 项正式测试全绿，但没有覆盖这些组合。按交接的前九单元计数加总为 **0 P0、22 P1、16 P2**，不含已单列的 ARCH-独审-01/03，最终去重、排序由 Neon 负责。这是基线摸底，不批准发布或提前实施。

依据｜Owner e637（依交接转述）、原消息 msg_55ff6dec091b。AGENTS.md，docs/standards/{rust,database-and-api,security-and-testing,verification-commands}.md，openspec/specs/{monitor-observability,monitor-audit-logs,rbac-authorization}/spec.md，docs/monitor-domain-design.md，归档 openspec/changes/archive/2026-12-15-implement-monitor-domain/design.md（下称 D1–D5）。当前活动的前端迁移不属于本单元。

版本｜`/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`，master，基线＝对象 `d408302feb429ae2f17a086308963c83c4556fef`。工作区首尾干净，落后 origin/master 5 个提交，未更新。受控文件 SHA-256 `700548a1191275f62997d3ef7a7ffcce8eeb26e494544950d25ad4c9e7d47936`。

范围｜backend/crates/rhenium-monitor 的 22 个受控文件（21 个 Rust 文件 2,157 行及 Cargo.toml）。下文 src、tests 相对于该 crate；infra 指 backend/crates/rhenium-infra，API 与 Judger 分别指 backend/apps/rhenium-api、backend/apps/rhenium-judger。只读跟踪相关装配、数据类型、SQL、缓存和探测接口；未更改仓库、契约、OpenSpec、部署或任务状态。独立验收仅覆盖下述业务正确性与工程契约，不是漏洞挖掘或渗透测试。

## B7-独审-01 · P1 · 同一次总览对今日 AC 给出不同数字

- 依据与位置｜monitor-observability:24–30，D5:89–103；src/overview/service.rs:78–101,115–122、overview/queries.rs:19–99。
- 证据｜临时 PostgreSQL 18.3 实测原查询函数。唯一提交为 Pending，读 summary 后提交一次 AC 回写，再读同窗口的 verdicts 和 languages，得到 `today_accepted=0`、`today_verdicts.accepted=1`、语言 AC 合计 1。生产代码用 join! 在池上独立发起查询，复验控制了这一允许的先后顺序，不是完整 HTTP 端点压测。每条 SQL 各自正确，拼在一起却没有对应的数据库时点。5 秒缓存还会复用这一结果。
- 影响与目标｜判题回写、重判或新增提交时，面板无法核对数量。要求同一响应内同窗口各口径一致，不要求实时外部探针与 PG 共用事务。
- 参考改进方案｜在 load 内把 PG 部分独立成一个短只读 REPEATABLE READ 事务，统一窗口和时点；查询改接收同一连接，在第一次 SELECT 前设隔离级别。外部会话、MQ、Judger 与这个数据库任务并行。卡题提名可在快照内取出，释放连接后再 MGET；不要把网络等待放进读事务。备选为同一 SQL 的公共过滤集配合分组聚合，能减少往返，但查询和映射更复杂。仅用同一连接或默认 READ COMMITTED 事务仍不足。
- 关闭条件｜用两连接同步点重放 Pending→AC、插入及重判，单响应内 `today_submissions` 等于 13 桶之和和语言提交之和；今日 AC 三者相等。允许完整旧或完整新结果；刷新后反映最新事实。趋势为滚动 24 小时，不能强行等于今日总数。

## B7-独审-02 · P1 · 异常列表还显示未解决记录，未解决总数已为零

- 依据与位置｜monitor-audit-logs:9–15，D5:127–136；src/errors/service.rs:90–136；写侧 errors/resolve.rs:48–73,108–123。
- 证据｜真实 PG 和原 `errors::service::list`。只有一条未解决记录，按 `is_resolved=false` 查询。SQLx 读池限制为一条连接，在第一条查询释放连接后通过另一池完成解决。实返 `items.len=1, items[0].is_resolved=false, unresolved_count=0`。未改生产 SQL。与 01 是相同类别但不同端点、独立可复验，不重复算 B5 的比赛问题。
- 影响与目标｜多人值班时，当前列表和待办数无法同时成立。须统一数据库快照，但不要把总数错误缩小成当前页数。
- 参考改进方案｜列表和计数共用只读可重复读事务；或一次 SQL 以共同筛选集分别生成页面与计数，保证空页也能取到总数。保留 `id DESC`、size+1 和按 service/level/trace_id/error_code 统计全范围未解决数，计数不要套用当前游标或将 `is_resolved=true` 当成未解决计数条件。
- 关闭条件｜单记录竞态只允许“1 条未解决且总数 1”或“空列表且总数 0”；附两页、空尾页及按已解决过滤的对照，下一次查询看到已提交的更改。

## B7-独审-03 · P1 · 同一时区跨零点复用昨天的“今日”数据

- 依据与位置｜monitor-observability:24–30，src/lib.rs:22–24,44–47、overview/service.rs:20–35,56–67；tests/monitor_domain.rs:262–284 只验证了窗口计算。
- 证据｜使用生产 `today_window` 和实际 `MonitorRuntime.overview_cache.try_get_with`，只替换时间输入和返回已知数量的加载函数。UTC+8 下，2026-12-17 15:59:59 UTC 与 16:00:00 UTC 对应本地 12 月 17 日 23:59:59 和 12 月 18 日 00:00:00。窗口已切换，但缓存键都为 480；前一天夹具 7 条、新一天 0 条，实际两次都返回 7。不是系统时钟实等换日。
- 影响与目标｜旧日加载结果在有效期内，或跨午夜才完成回填时，新一天首屏可显示前一天全部提交。5 秒内允许同日数据略旧，不应混用两个自然日。
- 参考改进方案｜键改为 `(offset_mins, window_start_utc)`，沿用容量 64 和 TTL 5 秒。加载器捕获生成键的同一个窗口，旧加载结果只写旧日键。单纯午夜清缓存不能排除旧请求晚回填。若部署明确允许跨日陈旧需先修订验收口径。
- 关闭条件｜正负偏移及非整小时偏移，午夜前预热，午夜后立即读应为新日数据；故意让旧加载晚于新加载完成也不能覆盖新日。保留同一日期同一偏移合并加载和偏移越界 400。

## B7-独审-04 · P1 · 存储遍历出错仍报健康，慢扫描没有独立降级时限

- 依据与位置｜monitor-observability:9–14，D5:78–87，docs/monitor-domain-design.md:130–150；src/system/service.rs:47–55,75–85、system/dto.rs:122–132，infra/src/storage.rs:138–162,191–234。外层 API/src/http.rs:173–194。
- 证据｜临时目录中预期的 upload 目录实际为普通文件，读取目录失败。调用原 `measure_usage` 并按生产 `StorageHealthDto::from` 转换，实得 `healthy=true, truncated=true`。遍历把 I/O 失败和预算截断合为一个标志，DTO 对正常返回的统计一律写 true。另静态确认：`spawn_blocking(...).await` 没有扫描截止时间；`join!` 等待所有探针，30 秒是缓存 TTL，不是扫描时限。未实测磁盘挂起，也不将“约定可缺失目录”或“达到条数上限”当成损坏。
- 影响与目标｜磁盘不可读或目录结构异常时管理员看见健康标志；冷读过慢还可能令外层超时而拿不到其他组件结果。与 A2 的目录软链问题无关。要求能区分正常截断与读取失败，单组件异常不拖累整体 200。
- 参考改进方案｜为存储测量返回独立的错误/不完整原因，正常达到预算保持 truncated，实际读失败置 healthy=false，仍可保留已测数字。给扫描加短于 HTTP 预算的独立等待上限，超时返回降级结果；限并发的许可由阻塞任务持有至真正退出，必要时增加协作式截止检查，避免仅取消等待而反复堆积扫描。维持既有跳过策略及不返回宿主路径的约束。
- 关闭条件｜正常目录、允许缺失、深度/条目到限、非目录或 I/O 错误、延迟扫描分别验证；错误时仅 storage 降级，其他健康项仍可返回 200，同一运行时连续超时不会无限新增扫描。

## B7-独审-05 · P2 · 指标正文不可解析时没有指标异常提示

- 依据与位置｜monitor-observability:9–18、D5:81–87；src/system/service.rs:224–245,247–303、overview/service.rs:113–114；Judger/src/http.rs:79–95。
- 证据｜自有回环模拟服务，两条请求均 200。正常 data 包络及补空白至 65,536 字节均取到 permits=6；65,537 字节按预期降级。非 JSON 或空正文却得到 `reachable=true, permits=None, error=None`，因为解析错误被替换成 Null。此时 HTTP 确实可达，不认定节点宕机或整个服务故障；问题是观察者无法区分指标解析失败与兼容旧节点的缺字段。
- 参考改进方案｜在 `probe_judger` 将无法反序列化的正文与合法对象中缺少可选字段区分。推荐沿用现有失败分支和固定摘要；若产品希望 reachable 只表示 HTTP 通，则保持 true 并使用已有 error 字段标注指标不可用，同步说明在线数口径。不要把 `go_judge_reachable=false` 等价于 Judger 自身离线。
- 关闭条件｜空或无效正文须有可识别、固定的降级信息，不能返回正文；合法扁平/包络、缺可选字段和上述长度边界仍按约定处理。该项不是 B1 的无上限缓冲问题。

## B7-独审-06 · P2 · 日志筛选文本与数据库约束不一致，非法值被归为内部错误

- 依据与位置｜monitor-audit-logs:9–15,21–34,36–41，D5:128–165；src/errors/service.rs:20–30,60–63,96–112、errors/validation.rs:32–42、errors/resolve.rs:106–118、operation_logs/service.rs:19–29,58–77，core/src/error.rs:199–225（backend/crates/rhenium-core）。
- 证据｜PG 临时库直接调用服务，含嵌入零字符的 trace_id 返回 Internal；同类文本分别用于批量 error_code、列表 error_code 和操作记录 target_type，经 IntoResponse 均得到 500。不是伪造 HTTP 实测。影响限于异常输入，未见批处理写入成功；属于错误分类和可诊断性问题。
- 参考改进方案｜统一三个文本规范化入口，保留 trim、字符长度及枚举限制，绑定 PostgreSQL 文本前明确拒绝 NUL，返回 ValidationFailed。不要把所有数据库错误一概转换成 400。
- 关闭条件｜三条路径均应在查库前返回 400，失败批次不改记录且不记成功审计；正常 Unicode、边界长度和含 `%`、`_` 的字面值保持精确匹配。

## 验收覆盖与跨单元复核

**路由与 OpenAPI**｜API/src/main.rs:80,198–201,307–329 → src/lib.rs:56–78 → errors/mod.rs:16–29 → errors/resolve.rs:21,44,87,105。八个操作均先认证、再要求 monitor:view；两项写额外要求 monitor:manage，并在 handler 和 service 复核。不是“仅 manage”替代 view。现有 tests/monitor_domain.rs:117–144,207–223 用提取计数器覆盖只读者两项写 403 及匿名批量写 401；不是八条完整线上身份矩阵。Python 解析受控 contracts/openapi.json，对照 API/src/openapi.rs:331–356,418–425 及各工厂，8 个 operationId 在全局均出现一次，均声明 bearer_auth 或 cookie_auth，无匿名替代项。权限细分由运行时实施。逐项结果：

|方法、相对 /api/admin/monitor 路径|operationId|路径或查询项|
|---|---|---|
|GET /system|monitor_system_health|无|
|GET /overview|monitor_overview|tz_offset_mins|
|GET /stuck-submissions|monitor_stuck_submissions|threshold_secs, limit|
|GET /errors|monitor_list_errors|cursor, size, service, level, is_resolved, trace_id, error_code|
|GET /errors/{id}|monitor_error_detail|id 路径|
|PATCH /errors/{id}/resolve|monitor_resolve_error|id 路径 + JSON|
|POST /errors/resolve-batch|monitor_resolve_error_batch|JSON|
|GET /operation-logs|monitor_operation_logs|cursor, size, user_id, op_type, target_type, target_id, is_success|

**健康与总览**｜system_cache 5s，storage_cache 30s；同键 get_with/try_get_with，并发 PG/Redis 各 3s；MQ 4 队列独立被动 channel、共用 3s，失败关闭另有 500ms 预算；ApiMetrics 使用原子槽及单调时钟。Judger 当前装配一个 URL，8 个许可、取许可后 2s，health 与 metrics 并行；health 只看状态，不全量读 body。指标逐块限 64 KiB、数值及布尔字段投影，标签仅取 host/port，禁重定向。src/lib.rs:30–35 没有显式 no_proxy()；锁定的 API 依赖树未启用 reqwest system-proxy feature。没有做环境代理路由验证，不把它写成“已证明禁用”，也不推断真实代理转发。概览各偏移缓存独立，但不同偏移会各自触发下游采样；未做多节点压力。

今日范围按当地午夜换算 UTC 半开区间；summary、13 状态与语言口径一致但有 01/03。小时图按归档 D5:102 为当前小时及前 23 小时，不是从本地午夜到次日；实测返回 24 桶，SQL 使用 generate_series 补零。docs/monitor-domain-design.md:154 的“全部”比 D5 宽，按更具体定义验收。活动比赛按结束时间排序取 20，聚合待判与管理员未读，无逐比赛查询。Redis 在线数异常回 0、MQ 队列未知为 None，按 D5 处理。

**卡题**｜src/stuck/service.rs:20–77,94–165；db/migrations/0003_submission_intermediate_idx.sql:1–3；infra/src/cache/client.rs:76–115,383–403。只读，无自动重投或写状态。旧提交刚更新不入选；只按 5/6/7、updated_at 和有效阈值 30–86400 秒，默认 300。按时间、ID 升序取 1–200 候选（默认 50），单次 MGET，按 ID 与尝试版本核对，匹配取较新时刻，缺失/无效/旧版回退 DB。PG 谓词对照仅选中 400 秒未更新的行；真实 Redis 未跑。D5:98,119–125 明确候选先限再过滤，可不足 limit；总数超过 200 时直接用数据库值，系已知近似，不另计。B6-独审-04 的重复进度可在 PG 提名之前延后纳入，A2-独审-10 属写侧，均保留原编号。B6-独审-02 的排队索引不是概览 pending_queue_length，后者取 RabbitMQ judge.task 消息数（overview/service.rs:98,110–112），未确认直接传导。

**异常与操作日志**｜默认 20、上限 100、正游标、id DESC、size+1；精确等值参数，不含 LIKE，故不需转义通配符。异常摘要无 detail/context，详情按规格提供；操作日志 LEFT JOIN username，缺用户时实测仍保留记录。detail 为原 JSON 投影，无统一读取端掩码；当前处置审计只构造目标状态、模式、数量及过滤摘要，未据此推断全部上游历史写入均已脱敏。批量按 D5:146 去重后 1–500，不得混用或空作用域；两次同批并发实测影响数 1、0，各一次请求审计。强制审计插入失败时单条变更回滚。单条重复设置同一目标状态仍记录每次请求，未将“每请求留痕”误判为重复业务变更。

## 验证记录与交接

- 亲自执行：`git status -sb`、`git rev-parse HEAD`、交接 `git ls-files -z ... | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum`、`git diff --check`；首尾一致。`cargo tree --manifest-path backend/Cargo.toml -p rhenium-api --locked -e features -i reqwest` 和 Python 只读解析生成物。未运行回写命令。
- Rust/Cargo 1.100.1；离线、独立临时 CARGO_TARGET_DIR，dev/test debug=0。`cargo fmt --manifest-path backend/Cargo.toml -p rhenium-monitor -- --check`、`cargo test --manifest-path backend/Cargo.toml -p rhenium-monitor --locked -q`、`cargo clippy --manifest-path backend/Cargo.toml -p rhenium-monitor --all-targets --all-features --locked -q -- -D warnings` 首尾通过。6 单测 + 14 集成，0 失败、0 忽略；与 Gemini 的基线数字一致。未把包级验证当全仓门禁。
- 补证见同目录 `Evidence.md`：归档副本仅新增临时测试文件；`cargo test ... --test audit_b7 --no-run` 后分别运行 `b7_pg`、`b7_io_day`、`b7_local_metrics`。真实临时 PG、原缓存与 DTO、自有回环 HTTP 模拟各有边界。最初配额/沙箱阻断已解除，临时数据库已关闭。未连接真实 Redis、RabbitMQ、部署 Judger，未运行全栈端点、磁盘挂起或压力测试。不把历史归档 live_e2e 当成本次实测。
- 复审记录｜—。交还 Neon｜依 e637 登记终单元并汇总，涉及持久行为、契约和审批的改动按项目流程另行提案；不直接派修、改动或归档。原消息 msg_55ff6dec091b。
