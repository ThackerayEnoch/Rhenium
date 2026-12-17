# Unit B4（`rhenium-problem`）只读独立审计报告

## 代码终审 · Audit-B4 · 第 1 轮 · FINAL_APPROVED

审计范围｜Rhenium `master @ d408302feb429ae2f17a086308963c83c4556fef`，核心为交接列出的 `backend/crates/rhenium-problem/` 24 文件；按需只读核对 OpenSpec、`db/migrations/0001_init.sql`/`0004_problem_judge_case_mode.sql`、StoragePaths/API 路由及 `rhenium-judger/src/testcase.rs` 文件边界。

版本｜仓库 `/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`；分支 `master`；HEAD `d408302feb429ae2f17a086308963c83c4556fef`；审计开始时工作区干净。内容快照 SHA-256 `ecfae7620c233640ac9b83d7442781ad9e4f73055a2be33bdc8b4d34a20dbc09`。期间确认本地 `master` 落后 `origin/master` 2 个提交，未切换分支或更新；本结论只针对指定快照。

结论依据｜未发现 B4 新增 P0/P1。发现一项受授权题库编辑权限限制的导出内存峰值问题（P2，不阻塞本单元通过）；另核实了既有跨单元延期项仍然存在，依照交接要求只关联、不重复编号。B4 通过不等于 ARCH 项已关闭，也不替代全量审计总台账的总体放行。

### B4-独审-01 · P2 · 测试点 ZIP 导出将全量结果缓存在单个 Vec，题目累计数据没有总量上界
- 依据与位置｜`openspec/specs/problem-testcases/spec.md:20-28` 要求导出题目全部测试点；同规格:31-40 仅约束单次 inline / multipart / ZIP 导入，未规定每题累计上限。实现位置：`backend/crates/rhenium-problem/src/testcase/read_handlers.rs:89-131`、`testcase/service.rs:138-157`；相关存储配置 `backend/crates/rhenium-infra/src/config.rs:44-59`，每次 ZIP 解压限额由 `StoragePaths::max_testcase_uncompressed_bytes()` 返回。
- 证据｜静态确认，未做资源压力或攻击性验证。`export` 读取该题全部 `problem_case` 行，并在 `spawn_blocking` 中调用 `export_zip`；`export_zip` 用 `ZipWriter<Cursor<Vec<u8>>>` 将所有文件追加到内存 Vec，再整体作为 `Body::from(bytes)` 响应。当前没有每题测试点数量/累计字节限额；单次 ZIP 解压限额不覆盖多次 append，JSON 创建接口也允许反复追加测试点，因此题目有效测试数据总体积可超过单次 256 MiB 默认解压限额。并发导出时，每个响应会独立持有完整压缩包缓冲区直至发送完成，峰值 RSS 会随导出数据和并发请求增长。没有执行内存耗尽验证。
- 影响｜持有 `problem:testcase:manage` 且满足题目归属或 `:all` 权限的用户，在大量测试数据的题目上触发导出，可能使 API 进程内存短时大幅上升；并发情况下可能降低服务可用性甚至触发 OOM。鉴权降低了外部匿名滥用面，所以定为 P2，而非已确认的核心流程整体不可用。
- 修正目标｜全量导出不能因先把整个 ZIP 缓存在进程内存而令内存随题目总数据量无界增长；超出批准资源预算时应有确定的流式或拒绝行为。
- 参考改进方案｜推荐将 `export_zip` 改为在受限阻塞任务中写入 `storage.tmp_dir()` 下唯一临时 ZIP 文件（ZipWriter 可写入可 seek 文件），完成后用 `ReaderStream` 分块返回并在响应结束/取消时清理临时文件；对并发导出另设小型信号量，防止大量临时磁盘与句柄占用。若运维更倾向固定资源上限，可在开始压缩前从元数据计算每题输入/输出总字节数，超过 `max_testcase_uncompressed_bytes` 则返回明确业务错误；但这会限制既有“导出全部”的能力，需 Owner/规格决定，不能静默截断。主要回归风险是取消响应时临时文件泄漏、流中断和 ZIP 尾目录未完成；用 RAII 临时文件清理并仅在 ZIP writer 正常 finish 后开始发送。
- 关闭条件｜构造一份大于设定内存预算、由多次 append 合法累积而成的测试点集：若采用流式方案，导出得到可完整解压且与源 `.in/.out` 字节一致的 ZIP，验证 RSS 不随完整 ZIP 尺寸等量增长，正常结束和取消均清理临时文件；若采用显式总量上限方案，超限必须在创建大 ZIP 缓冲前失败，边界以内的 ZIP 完整可解压、所有文件内容准确。并发导出符合配置的并发预算。

已知跨单元问题（不在 B4 新增计数）｜
- `ARCH-独审-01`（先前 8.6 审计 P1，未核销）：同路径 testcase 文件原位替换与仅携带 `judge_version` 的任务不形成不可变输入快照；B4 的 `mutation_handlers.rs`/`archive_handlers.rs` 仍复用文件名原位发布，Judge 侧仍按题目目录读最新路径。本次不重复编号、不声称解决，关闭仍须用旧任务/新文件版本隔离回归。
- `ARCH-独审-03`（先前 8.6 审计 P1，未核销）：上传配置默认单次归档 100 MiB、单次实际解压总量 256 MiB；`backend/apps/rhenium-judger/src/testcase.rs:9-10,43-61` 执行端单个测试文件硬限为 64 MiB。故 ZIP 可合法上传但某个单文件大于 64 MiB，判题读取失败；multipart 单文件同样可能超执行端上限。此为已有跨单元缺陷，按原编号交总台账，不另建 `B4-独审`。
- `A2-独审-02`（StoragePaths 基目录软链可信边界）与 `B3-独审-01`（通用 Redis DEL 失败被吞）仅按交接范围核对关联处，不重复计数。本模块题库可见性查询未使用 Redis 题库内容缓存，因此未发现 B3 该缓存根因在公开题目查询上的直接重现。

验收覆盖｜
- 禁止硬删除题目｜`problem` 模块仅有创建、读取和更新路由，无题目 DELETE handler/SQL；testcase/tag 关系删除不等同删除题目。满足（路由与 SQL 静态搜索）。
- 三级题目访问｜公开列表 SQL 限 `visibility=1`，隐藏详情在内容投影后权限判定但在返回前一致拒绝普通 caller 为 `ProblemHidden`；admin update 在 row lock 后核对 owner 或 `problem:update:all`。测试覆盖问题路由无删除、权限错误及代表性公开边界。满足（静态及单测；未连接 PG 做权限端到端）。
- 题目版本和事务｜判题配置字段更新使用 SQL 条件递增 `judge_version`；测试点新增、编辑、替换、导入、删除均锁题目并在 DB 事务中递增版本及写操作日志。ZIP/文件更新先 staging、失败回滚文件变更。既有不可变文件快照问题沿用 `ARCH-独审-01`，不得误写为已解决。
- ZIP 安全｜entry count 限 1000；验证 header 一致性、拒绝加密/软链/绝对路径/穿越/多层目录与不配对，按每条实际解压字节累计上限；仅在 staging 通过校验后安装。相关静态路径与 15 项集成测试覆盖 Zip Slip、配对、压缩炸弹、软链、entry 上限、单包装目录。
- 单文件限制｜入口受 archive/body 配置，执行器读取端单文件 64 MiB；配置错位为既有 `ARCH-独审-03`，本单元核对确认仍存在并关联，不重复计数。
- 测试点访问权限｜route prefix middleware 和 service 的 owner/`:all` 检查分别覆盖权限与资源归属；list/preview/download/export 全走 `require_case_owner`，写操作事务中重检。未发现学生无权限读测试点的路径。
- 标签与语言｜标签 CRUD 需要 `tag:manage`，唯一冲突映射、关联清理与审计在同一事务；题目绑定通过 enabled language/tag 行锁校验。公开语言 DTO/SQL 不包含 `compile_command`，无 HTTP 写语言路由。满足（静态核对；种子集合以前置审计为基线，未重新逐项计数）。
- 题目图片上传｜permission middleware 位于 multipart handler 之前，权限为 `problem:create` 或 `problem:update` prefix；读取单 file、逐块限额、StoragePaths MIME/扩展/魔数校验，UUID 命名且审计失败尝试清孤儿。图片读取响应 OpenAPI 的通用 `text/plain` 漂移已经在 B3 `B3-独审-03` 记录，B4 不重复编号。

验证记录｜
- 亲自运行：`git status --short --branch`、`git rev-parse HEAD` 与交接 SHA-256 复核命令；工作区干净，HEAD `d408302...`，快照 `ecfae762...`。本地分支显示 `master...origin/master [behind 2]`；未 fetch、切换或更新，审核对象按交接固定。
- 亲自运行：`CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/tmp/rhenium-b3-audit-target cargo test --manifest-path <repo>/backend/Cargo.toml -p rhenium-problem --locked`；结果 1 个单元测试 + 15 个 `problem_core` 集成测试通过，合计 **16 passed、0 failed、0 ignored**；doc tests 0。
- 亲自运行：`CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/tmp/rhenium-b3-audit-target cargo clippy --manifest-path <repo>/backend/Cargo.toml -p rhenium-problem --all-targets --all-features --locked -- -D warnings`；exit 0。
- 未运行：真实 PostgreSQL/Redis 并发和 Judge 消费端到端；多节点或并发 ZIP 导出内存压力；修改契约的生成/回写命令。Cargo 产物位于 `/tmp`，未改仓库。
- 审计仅只读，没有改动仓库、OpenSpec 或契约。

复审记录｜—（B4 首轮独审）。`ARCH-独审-01/03` 依交接维持原编号并列为仍存在/待总台账核销，不视作本报告关闭项。

交还 Neon｜B4 本单元无 P0/P1，可按本审计范围 `FINAL_APPROVED`；记录 `B4-独审-01` P2 供统一排序处理，修复时按本报告关闭条件验证。继续将 `ARCH-独审-01/03` 按原编号纳入总台账，不与 B4 新编号混并；本结论仅覆盖指定 d408302 快照。
