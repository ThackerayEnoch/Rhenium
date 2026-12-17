# 代码终审 · Audit-B6 · 第 1 轮 · FINAL_CHANGES_REQUESTED

状态 | FINAL_CHANGES_REQUESTED | backend-full-audit | Audit-B6 | — | 第 1 轮 | Item 39

**结论｜新增 0 P0、3 P1、2 P2。** 数据库内的终态抢占、重复回包和重判重算通过了本次针对性验证。阻塞项在提交后的三个不同环节：请求取消后没有人接续投递，终态清队失败后没有人补清，索引拒绝时没有发布却返回成功。均属 d408302 存量问题。按 e637 先登记，不提前实施。

依据｜Owner e637（依交接转述），原消息 msg_5073dc827dd2；AGENTS.md，docs/standards/{rust,database-and-api,security-and-testing,verification-commands}.md，docs/schema-and-requirements.md §2.2–2.4，docs/judger-domain-design.md，openspec/specs/{submission-lifecycle,judge-result-and-rejudge,judge-messaging,judge-cache-queue,rbac-authorization}/spec.md，归档 2026-12-11-implement-submission-domain-core/design.md D2–D5，monitor-observability:36–45。没有与本次只读摸底对应的待实施 Change。

版本｜`/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`，master，基线与对象均为 `d408302feb429ae2f17a086308963c83c4556fef`；首尾本地干净、落后 origin/master 5 提交，未更新。交接命令 SHA-256 `cba6fad427652e0c060990299e87ec32a332a7772c39c313cfbfc914d1e22df4`。该 find 实际含 24 文件：20 个受控文件（19 Rust、2,308 行，加 Cargo.toml），另有 .gitignore:15 排除的 bindings/{ContestId,JudgeTaskMessage,ProblemId,SubmissionId}.ts。仅对 git ls-files 所列 20 文件做同序摘要为 `a693262b046e70b5a3b631e63e114ef8c2bd47df12c84511ef53684b03a2d7c8`。未把忽略产物当作发布契约。

范围｜下文 src/、tests/ 相对 backend/crates/rhenium-submission/。核对入口装配、提交、任务快照、结果消费、统计、重判、查询及必要的 infra/core/monitor 接缝。无仓库写入，无契约生成或 OpenSpec 修改。只验证业务正确性、交付契约与既有测试；不作漏洞挖掘、攻击性验证或发布批准。

## B6-独审-01 · P1 · HTTP 等待被取消后，整批已重置，后续任务没有投递者

- 依据与位置｜submission-lifecycle:10,21–23；judge-result-and-rejudge:25–30；src/rejudge/service.rs:68–105,108–117，src/submit/service.rs:141–153,172–199；backend/apps/rhenium-api/src/http.rs:173–194，config/api.example.toml:16，infra/src/mq.rs:26,191–215（infra 指 backend/crates/rhenium-infra）。
- 证据｜真实 PG + 替身，已复现。两条记录一起重判，先整体清明细、重算、记日志并提交。第一条进入模拟发布等待，500 ms 后取消外层 future。PG 返回 `(id,版本,状态)=(1,4,5),(2,2,5)`，旧统计和明细已清零，模拟索引只有 1，发布只开始 1/2。第二条尚未被处理，故既无任务也未走失败 CAS。对照：同一发布接口显式返回 Err 时，单项 failed_count=1，数据库 `(1,3,10)`。500 ms 是缩短的取消试验，不是生产阈值；生产 HTTP 示例为 30 s，每项确认等待最多 10 s，批次最多 5000 项串行等待。即使单项均不超时，累计也可超过整请求预算。单个提交同样由请求持有提交后的派发 future；该分支为静态推断。
- 影响｜正常判题已撤销但没有后续结果来源，可能长期 Pending。stuck/service.rs:45–76,94–160 检索而非恢复。不能断言在途第一条一定未到达 broker；证明丢失的是尚未启动的后续项。进程退出、补偿 UPDATE 自身失败也没有本地持久接手记录。
- 修正目标及参考方案｜在插入/重置事务内按 `(submit_id, submission_judge_version)` 唯一记录待派发工作，固定任务对应的输入引用与版本。提交后由可恢复的调度者认领；HTTP 可等待结果但不是唯一执行者。每项先确认仍属当前尝试，索引成功后才发布，收到正确认再记完成。明确已失败的现行项沿用 10/503 或 failed_count，结果不明与进程退出须可核对或幂等重投，不覆盖新版本。若需暂存任务内容，应沿用受控数据边界与保留期，不能放入轻量状态缓存。不要把简单增大超时或裸 spawn 当成持久保证。迁移及返回语义变化须经审批。
- 备选｜若只修请求取消，可由受监督、停机可排空的独立工作队列接续，代价较小但不能覆盖进程崩溃；仍需可区分未派发与已确认在途的持久对账依据。
- 关闭条件｜分别在 COMMIT 后、首项确认前、批次中途取消并重启，复验每个现行尝试有已确认任务或明确失败结果；旧版本不复活，确认丢失重投统计只算一次。保留显式发布失败 503/10、批次失败计数和故障日志。

## B6-独审-02 · P1 · 终态已提交但移出排队索引失败，重投也不会修复

- 依据与位置｜judge-result-and-rejudge:12–19；judge-cache-queue:22–33；src/consumer/handler.rs:65–68,91–111,159–181、consumer/mod.rs:46–51,103–114，submit/service.rs:180–185，query/detail.rs:169–174；infra/src/cache/client.rs:262–268,298–350、keys.rs:167,185–193。
- 证据｜真实 PG + 集合替身。预置 ID 1，令 finish_pending_submission 返回临时 Err。终态和统计已提交，delivery_decision 得 Ack。恢复后重放同版本终态，已终态分支直接成功，索引仍有 `{1}`。真实 Lua 只有进入 store 才 ZREM，状态对象的 EX 不作用于独立 ZSET。后续 ID 的 ZRANK 因此可多算已完成项。不是 B3 的批量 DEL 问题，也不依赖 A2-独审-10 的非法状态。未连接真实 Redis，未发送真实 ACK。
- 影响｜用户查询自身判决可由 DB 兜底，但后续排队人数不由该 DB 兜底。长时间残留无法靠状态 TTL 自动解决。发布失败补偿后清队调用也有同样边界。
- 修正目标及参考方案｜让终态与失败补偿在数据库事务中记录可重试的按版本清理意图；复用 01 的持久任务设施即可。提交后立即试写 Redis，失败保留意图，恢复时按当前尝试核对再原子清理；索引应有可核对的版本归属，不能对仅含 ID 的新重判无条件 ZREM。重复同版本终态可触发幂等修复，不再计数。只将 ACK 改为 requeue 不够，现有重复分支会跳过清理。可保留归档设计 D5 的即时 best-effort，但须另有最终收敛路径。
- 关闭条件｜真实 Redis 预置 A、B 排队，A 完成或变 10 时注入清理失败，再恢复；有/无回包重投两条路径均应使 B 的 queue_ahead 回到 0，A 统计不重复。若 A 已重判，旧清理不得移除新尝试。补 DB 已提交、进程尚未写缓存即退出的用例。

## B6-独审-03 · P1 · 入队 CAS 返回 false 时，零次发布也被当作成功

- 依据与位置｜judge-messaging:38–48；judge-cache-queue:9–20；src/submit/service.rs:147–153,172,203–215、rejudge/service.rs:89–105；infra/src/cache/client.rs:294–299,322–368。
- 证据｜隔离试验中直接注入 Ok(false) 得 `total_count=1, failed_count=0, publishes=0`，当前行仍为 Pending。另用同步点暂挂 A 的提交后失效，B 对同一记录重判并先索引新版本，再恢复 A；按生产 Lua 的“高版本拒绝低版本”规则建模，两个请求都返回 `(1,0)`，总发布调用仅 1 次，最新 v8。前者是注入分支，不代表健康 Redis 必然拒绝当前新版本；后者说明即使合理跳过旧版也不能称其已确认。未证实重叠请求造成最新版本丢失。
- 影响｜发布成功、已被新版取代、当前仍未派发三种结果不可区分，管理员不能根据返回值核对本轮实际发布量。此处 future 正常返回，独立于 01 的取消和 02 的终态清队。
- 修正目标及参考方案｜publish_pending 返回显式 Confirmed / Superseded / Unconfirmed。只有实际确认才是 Confirmed。false 后查 PG 当前版本与状态：已取代的旧工作不发、不把新尝试标 10；仍为现行 Pending 时核对同版派发凭据，未确认则重试、对账或依失败契约补偿。保持原 DTO 时未派发项计入非成功并记录原因；如需单列 skipped_count 先审 API 契约。切勿一律绕过 CAS 发布或删除较新索引。
- 关闭条件｜复跑两请求反序入队和现行版本索引拒绝。两次响应的已确认数与实际确认数相等，较新任务不受旧请求影响；未确认的现行 Pending 有恢复责任人或明确失败。覆盖普通提交无正确认不得返回“已排队成功”。

## B6-独审-04 · P2 · 迟到或重复的同阶段进度会刷新数据库活跃时间和节点

- 依据与位置｜judge-result-and-rejudge:10，monitor-observability:36–45；src/consumer/mod.rs:24–36，consumer/handler.rs:75–89，query/detail.rs:145–167；db/migrations/0001_init.sql:21–26,699–701；infra/src/cache/client.rs:338–348，backend/crates/rhenium-monitor/src/stuck/service.rs:20–39,122–131。
- 证据｜PG 实测同次 Judging，先 8/10、nodeB，再迟到的 2/10、nodeA，再重复该旧消息。三个节点读数 B→A→A，数据库 updated_at 每次递增。原因是状态等秩也执行 UPDATE，触发器使用 NOW()；真实 Lua 对同阶段 passed_cases 另有更严格判断，但它在 DB 写之后。缓存替身不用于证明 Redis 数值回退。
- 影响｜状态码没有从 7 降到 6，终态与计数未损坏；节点归属和卡住时长却可能失真，迟到消息可推迟巡检命中。未实测完整巡检延时。
- 参考改进方案｜数据库严格区分阶段跃迁与进度推进。需要持久心跳时保存本尝试已接受的进度水位，进度更高才更新时间与节点，重判时同步清空；保留直接 Pending→Judging。不能仅把 <= 改成 < 后仍用 rows_affected 控制所有进度缓存写，否则有效同阶段进度会丢失。
- 关闭条件｜8→2→2 不改有效节点/时间，8→9 正常推进，重复 Started 不延迟巡检；版本切换可从零开始，旧消息不改新状态。

## B6-独审-05 · P2 · 批量重判在判定上限前加载全部代码，之后重复载入相同判题配置

- 依据与位置｜交接性能项，src/rejudge/service/scope.rs:66–79、rejudge/service.rs:36–75,92–98、submit/task.rs:40–72；src/submit/service.rs:19–32。静态确认，未压测。
- 证据与影响｜LIMIT 5001 同时 SELECT code 并 fetch_all，之后才判超限。5000 份各 65536 B 的合法源码合计 312.5 MiB；同题 SPJ 又按每行请求返回并持有独立源码字符串，在同为 64 KiB 时两部分约 625 MiB，未含其他对象和网络缓冲。这是数据量估算，不是 RSS 实测。5001 项拒绝已用小样本内容实跑，不代表大数据负载验证。
- 参考改进方案｜先按现有顺序锁最多 5001 条轻量目标，超限立即退出。按 `(problem_id, contest_id, language_id)` 去重元数据，复用题目测试点；在同一批次快照约束下分段取得代码、限制派发在途数。与 01 协同，不把一次性全载换成逐行 N+1，也不在 DB 事务中等待远端确认。
- 关闭条件｜5001 超限不取大文本、不改记录。5000 同题与多赛混合时，批量查询数随分段数而非逐条增长；测峰值并核对每条源码、两个版本、语言与赛内限额对应正确。

## 验收覆盖与交界结论

- **提交**：src/submit/service.rs:19–79,95–153，task.rs:33–130。1–65536 UTF-8 字节、空白/NUL、非 sysadmin 冷却及分钟窗口（infra/cache/client.rs:135–184 的单 Lua），练习/赛内准入、启用语言交集、启用测试点非空，随后写 5、提交、建索引、发布。赛内工作人员 FullManage/Collaborator 可赛前测试，Viewer 不等于可试交人员；结束后拒绝。B5 已说明没有单独赛内封禁状态，账户生命周期沿用既有边界。任务分开携带题目版本、提交版本、judge_case_mode、有效限额、代码及文件名，非文件字节。
- **B5 的限额问题**：judge-cache-queue 主规格限定排队索引和状态缓存，未要求每次读取/物化赛内限额。submission-lifecycle:16–19 要求有效值；contest-problems-and-collab:17 要求更新时失效。B6 按 `(contest_id,problem_id)` 直接 SQL COALESCE，未写全局问题缓存；B5 的 PG 两赛一练习原查询对照继续适用，不作为 B6 新实测。现行 B6 主规格下不另计缺陷。docs/schema-and-requirements.md:63 描述的物化键、:48 的 Pub/Sub 与实际只见注册/失效不同，建议 Neon 统一说明哪些是启用缓存时的限定，不应为了补命中而再引入一份判题依据。ARCH-独审-01 仍覆盖元数据与用例分语句、文件非不可变版本的风险，ARCH-独审-03 不在 B6 重新编号。
- **消费**：consumer/handler.rs:30–111,114–147,165–213、consumer/mod.rs:54–128。先解析及核对当前记录。畸形与未知提交记录 API 错误并选择 DeadLetter；不匹配的尝试或已终态直接 Ack。5/6/7 数值秩与 core/judge.rs:50–61 一致。终态以 id+提交版本+中间态单 SQL 抢占，返回 DB 的用户、题目、比赛、创建时间；仅获胜者在同事务写用例和统计，COMMIT 后更新缓存、失效和判题系统错误日志，再作 ACK 决策。数据库错误映射 250 ms 后 requeue=true，不提前 ACK；本轮未证明所有数据库错误都可恢复。A2-独审-05 的节点字节/字符错位仍存在；A2-独审-10 属 Lua 未知状态，均不重复。根据给定生产者契约，未确认另一项会把合法终态当毒丸的限制。
- **统计与重判**：consumer/stats.rs:17–90、shared.rs:195–241、rejudge/service/scope.rs:20–119、rejudge/recalc.rs:11–60。终态和重判先锁提交，再按 ID 升序锁题、用户；批次按提交 ID 排序，未确认相反锁序。增量使用 ON CONFLICT，首次 AC 才加 solved_count，较早 AC 迟到可校正首解。重判按集合去重、版本加一、状态和指标重置、清明细、COUNT FILTER 排除 5/6/7/10，按 created_at,id 取剩余首解，重算和日志同事务。四种范围按现行 `judge:rejudge`（不是 `submission:rejudge`）及归属约束；按题默认仅练习，含比赛另需全赛管理；按赛题需绑定。未穷举线上锁等待。B3-独审-01 涉及 UserStats/UserProfile/ContestRank 的 best-effort DEL，不能由此推断数据库重复计数，也不同于 02。
- **查询与挂载**：lib.rs:24–62，query/list.rs:42–99、detail.rs:26–176、shared.rs:181–193。列表和详情用只读可重复读事务，游标正数、10–50 默认 20、倒序多取 1 条，用户、题、赛、语言与状态均绑定参数，mine 优先。按 D3 对练习、赛内、作者、全局权限和赛内共享/用例开关分开投影；列表无源码与诊断，作者也不自动取得用例，错误限作者或全量查看。状态按 DB 的 ID、版本和状态过滤缓存，缺失时返回 DB 字段，进度可空。B6 没有批量状态 HTTP 契约；MGET 在 monitor/stuck，候选上限 200，infra/client.rs:96–115,383–403 检查长度，交 B7 复验。stuck 不是自动重投服务。API main.rs:94–126,161–176 负责挂载与停机，消费最长等待 5 秒后 abort。OpenAPI 五操作中 3 可选登录、2 强制登录，四种重判请求已登记，内部判题任务和结果未成为 HTTP schema。

## 实测与未覆盖

1. 主工作区只读：`git status -sb`、`git rev-parse HEAD`、`git diff --check`、交接 find 双层 SHA、git ls-files 受控文件摘要；Python 读取 contracts/openapi.json 与 rg 核对键、路由、SQL。未运行同步生成命令。
2. Cargo/rustc 1.100.1，`CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/tmp/rhenium-b5-audit-target`；`cargo fmt --manifest-path backend/Cargo.toml -p rhenium-submission -- --check`、`cargo test --manifest-path backend/Cargo.toml -p rhenium-submission --locked`（0 库内、7 集成通过、0 忽略、0 doc）、`cargo clippy --manifest-path backend/Cargo.toml -p rhenium-submission --all-targets --all-features --locked -- -D warnings` 均 exit 0。与 Gemini 交接相符。中途临时副本复用 target 导致一次额外重跑误启动探针，因无测试专用变量 NotPresent 失败；另建全新 target 编依赖遇 /tmp 配额。仅清理临时 target 中该包构建物后，确认从指定仓库绝对路径重新编译，三项再次通过。未把这两次无效运行算作通过。
3. 非仓库复验：`git archive HEAD backend db/migrations` 解入 /tmp；临时包装 consumer::handler::process 和 rejudge::service::rejudge，调整可见性、模块引入和 CacheClient/MqClient 类型，保留原事务、SQL、状态决策和派发控制流。`cargo test --lib --locked --no-run` 编译，`initdb`、`pg_ctl` 仅私有 Unix socket、禁 TCP，`psql` 载入 0001–0004，测试二进制 `--nocapture`。首次套接字受沙箱阻断，获许后在独立空库运行，最终组合试验通过，临时库已停。详细观测见同目录 Evidence.md；通过表示复现断言成立，不表示缺陷已修复。
4. 未跑真实 Redis/Lua、RabbitMQ 确认及断连、真实 HTTP 取消、Judger、线上数据、全仓或多节点压力。PG 是实库、缓存与发布是替身、ACK 是决策值而非 broker 回执。现有 tests/submission_core.rs:188–250 仅断言纯转换与分桶、处置枚举，不能替代本轮实库验证。建议将复验转为实施方永久集成测试。

交还 Neon｜仅登记，不向执行方派工。B7 请核对 04 对巡检时长和 02 对队首观察的影响，不重复计数。十单元收齐后统一排序；持久派发设计、迁移及响应语义由 Owner 审阅。原消息 msg_5073dc827dd2。
