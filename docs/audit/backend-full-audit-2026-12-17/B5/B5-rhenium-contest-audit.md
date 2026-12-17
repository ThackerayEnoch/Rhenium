# 代码终审 · Audit-B5 · 第 1 轮 · FINAL_CHANGES_REQUESTED

状态 | FINAL_CHANGES_REQUESTED | backend-full-audit | Audit-B5 | — | 第 1 轮 | Item 39

依据｜Owner e637，原交接 msg_e999009949fb；AGENTS.md、docs/standards/{rust,database-and-api,security-and-testing,verification-commands}.md、docs/schema-and-requirements.md、docs/contest-domain-design.md；openspec/specs/{contest-lifecycle-and-access,contest-problems-and-collab,contest-rank-and-clarifications,media-uploads,rbac-authorization}/spec.md，归档 2026-12-11-implement-contest-domain-core/design.md（下称 D1–D6）。

版本｜`/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`，`master`，基线＝审计对象 `d408302feb429ae2f17a086308963c83c4556fef`。首尾工作区干净、落后 origin/master 5 个提交，未拉取。30 文件（29 Rust，4,052 行）快照 `1429a0e4fab54c5a48d6bb0848102a770c867d2e9fcc928fdcc96c7e371c8802`。以下 src、tests 相对 `backend/crates/rhenium-contest/`。

结论依据｜新增 0 P0 / 3 P1 / 1 P2。单题比赛的统计可在同一响应内报出分题 0 AC、全场 1 AC，已在临时 PostgreSQL 按生产 SQL 复现。另有受邀协作者业务能力和题单语言交集两处主规格与实现不一致。这里审的是基线行为，不是新增代码回归，也不是发布批准。

## B5-独审-01 · P1 · 同一次统计的分题结果和总计来自不同时间点

- 依据与位置｜contest-rank-and-clarifications:20–25、D4；src/rank/service.rs:89–125，src/rank/dto.rs:38–66。
- 证据｜亲测 SQL 层。statistics 在同一连接上分别查赛程、分题和总计，无共同快照。临时 PG 18.3 的隔离级别为 read committed。直接从源码抽取两条 SELECT 做 PREPARE/EXECUTE。单场单题，1 位选手，唯一提交在第 15 分钟，初始 Pending。连接 A 读分题后，B 将该提交改为 AC 并提交，A 再查总计。分题 submission_count=1、ac_count=0、other_count=1；总计 total_submissions=1、total_ac=1。把 A 两次读取放在同一 REPEATABLE READ READ ONLY 事务内重放，AC 变成 0/0。未通过 HTTP 或真实消息消费触发。
- 影响与目标｜比赛正常回写、重判或新提交期间，工作人员可得到没有任何单一数据库状态能解释的统计。要求同一响应总提交、总 AC 等于同口径各题之和；跨题人数须按用户去重，不能直接相加。
- 参考改进方案｜在 statistics 取 access 前开启短只读可重复读事务，以同一事务执行现有查询并结束；勿只复用连接或改成普通 READ COMMITTED 事务。也可将同一行集的分组和总计合成单条 SQL，避免跨语句快照，注意保留无提交题目、独立报名人数、跨题 DISTINCT、display_seq 顺序。前者改动较小；限制事务只覆盖数据库读取，不跨 Redis/网络等待。
- 关闭条件｜两连接以同步点分别穿插 Pending→AC、新增提交、改题单，单次响应只允许完整旧值或完整新值，下一次读到新结果；补一人两题检验 distinct_submitters 与 active_submitter_count。不要用延时猜测并发顺序。

## B5-独审-02 · P1 · 系统接受协作邀请，却不能兑现该邀请承诺的赛务操作

- 依据与位置｜contest-problems-and-collab:9–14,27–28，contest-lifecycle-and-access:31–32，contest-rank-and-clarifications:20–25；D1:31–33 vs D2:56–59、D6:121–132。src/contest/service.rs:117–137、contest/validation.rs:144–168、contest/participants.rs:149–171,185–198、shared.rs:73–109、contest/mod.rs:52–75,92–106、announcement/mod.rs:29–46、clarification/mod.rs:56–68、rank/mod.rs:27–33。
- 证据｜静态确认的正常使用失败。创建及替换协作者校验活跃账号、数量与排除创建者，成功后记录场次关系；角色解析据此得到 Collaborator，概览可显示 can_manage=true。但公告、名单、答疑状态还要求全局 contest:update 前缀，统计也另有后台读门。只有默认 user 权限的有效被邀请者不满足这些全局条件（db/seed/001_init_rbac_languages.sql:189–195 区分全局 collaborator 与 user），发公告会在进入场次服务前收到 403，而主规格场景要求成功并审计。不是断言所有协作者都失败。tests/contest_core.rs:70–108,434–542 将角色解析与普通用户拒绝分开验证，未串起成功邀请到履职。
- 影响与目标｜组织者看到已经配置好的值班人员，值班人员却不能完成承诺的赛务工作。必须让成功邀请、管理能力标志和实际可用操作一致，不能因修复授予跨场权限。
- 参考改进方案｜推荐按主规格由本场邀请承担本场赛务资格，运营类入口统一使用场次级资格检查，继续保留身份验证、写事务锁后重读、核心配置及协作者变更仅 FullManage、用户解析独立门槛。不要给受邀者自动加全局角色。现行设计另有无资格请求在访问业务库前拒绝的要求；应先审阅如何提供有效的场次资格证明，不能直接拆掉现有检查。
- 备选与决策｜若 Owner 要求保留 D2 的全局任职前提，创建与替换统一先校验资格，不合格则清晰拒绝整批，处理存量不符者、角色变动与能力展示，并修订主规格。实现较小，但收窄可受邀范围。请 Neon 先协调二者，不以设计冲突为由把当前半生效邀请判通过。
- 关闭条件｜按获批策略，用默认用户和具全局任职条件的用户分别走创建、替换、履职。凡邀请成功须能在本场发公告并产生同事务操作日志、管理名单、处理答疑和查看统计；若不具资格应在写入前明确失败，不留半套名单。保留核心变更限制，撤销邀请后能力标志与操作结果一致。

## B5-独审-03 · P1 · 赛题列表未提供主规格要求的逐题可用语言

- 依据与位置｜contest-problems-and-collab:16–21 把 `/problems` 与 `/problems/{seq}` 同列在带限额及语言交集的 MUST 中；D3:74–76 和 docs/contest-domain-design.md:94–95 仅明确详情。src/problem/service.rs:8–65,92–125、problem/dto.rs:12–22,33–47、problem/mod.rs:25–55；contracts/openapi.json:10850,10923。
- 证据｜静态、契约解析和 PG 原查询交叉确认。列表仅含题目信息、限额、计数、进度，查询及 DTO 都没有 languages；详情查启用交集。临时库同题支持 X、Y，另有停用 Z，比赛一允许 X、Z，比赛二允许 Y。详情查询依次返回 X、Y，列表均无语言。OpenAPI 同样只在详情中定义 languages。不是说判题任务误选了语言。
- 影响与目标｜按主规格消费题单无法判断每题可选语言，整场语言白名单不能替代逐题交集。须统一主规格、生成契约和运行时。
- 参考改进方案｜按当前主规格按 contest_id 和本页/本场 problem_id 集合一次批量查询启用交集，以 problem_id 分组，复用 ContestLanguageDto、按 sort_order/id 排序并装配列表，不循环查详情。实施方履行契约审阅、生成、只读比对与调用方核查。若 Owner 认定轻量题单只需限额，应先在主规格明确仅详情返交集，这一选择节省响应体但客户端须按题取详情。
- 关闭条件｜同场两题有不同交集、同题跨场不同交集，停用语言不返回；列表、详情、允许提交集合一致，查询次数不随题数增长。若选择缩小契约，须提供重新获审的条文和调用方验证，不能仅凭当前生成文件判定符合。

## B5-独审-04 · P2 · 冷榜完整加载并排序全部窗口提交

- 依据与位置｜交接风险 3、docs/contest-domain-design.md §5.3 已知边界；src/rank/service.rs:43–86、rank/scoreboard.rs:24–52,88–97，contest/validation.rs:71–82。
- 证据与影响｜静态确认，非 N+1。S 条提交先全部 fetch_all，再收集引用并按时间及 ID 排序；另为 U 名榜上用户分配 P 个单元格（P≤52）。临时存储 O(S+UP)，排序 O(S log S+U log U)，不是文档所称单纯线性。15 秒缓存和进程内合并降低重算频率，不限制一次冷榜成本。未压测，不宣称已超时或耗尽内存。
- 参考改进方案｜以现有纯函数为对照，按 created_at,id 有序分批读取并增量折叠，保留零提交者、非名单内有效提交人、排除集、一血及同分确定性；先查查询计划及临时磁盘开销。该改法消除应用中全量提交副本，不消除最终榜单大小。若需分页则另审对外契约。
- 关闭条件｜固定用户与题目数增加提交量，对比冷榜峰值和延迟，应用不再保留与全部提交数等长的两个集合；逐行、逐格结果与原引擎一致。作为已知容量债登记一次，不阻塞。

## 验收覆盖及边界

- 三种模式、三个阶段、两种可见性：shared.rs:19–27,123–162,190–233 与 tests/contest_core.rs:70–139 覆盖纯函数矩阵。大厅仅可见场次，private 另筛受邀方；隐藏概览对非工作人员 404，private 未入名单登录者 403，protected 未加入者 description=None、语言为空。赛题、公告、榜单共用 content：工作人员含 Viewer 可预览；普通人隐藏场次 404，可见且赛后 public 开放复盘，其他情形匿名 401、未报名 403、已报名赛前 403、赛中及赛后已报名可看。题目作者不是独立比赛身份。未见比赛主表硬删除 SQL 或 DELETE 主路由，现有工厂测试含 405。报名锁后重读，保护赛复用 hash_password/verify_password；未进行密码时序或在线鉴权测试。
- 需求校正：docs/schema-and-requirements.md:13,17,21、db/migrations/0001_init.sql:510,515,543,549–554 明确实时榜，private 即名单模式，没有第四种模式、独立赛内封禁字段或封榜切换；移除名单不等于永久封禁。澄清为私有一对一，不是公告广播。不要自行补造功能。D5/D6:98–102,115–118 另授 Viewer 只读观察，不清值班未读；本人兼观察者时按本人清用户侧。若 Owner 要求取消观察权限或增加公开回复，需单独审阅。隐藏题可被比赛绑定，D3 明确校验存在和启用语言交集，未另规定题目作者资格；如需新增资格要求请确认。
- 赛题 1–52、连续 0..N-1、重复题号/序号拒绝，字母由前端映射。src/contest/service.rs:152–224 事务更新题单与语言，日志同事务，提交后按旧∪新题号失效 ContestProblemLimits(cid,pid)。src/problem/service.rs:31–44,93–111 与 rhenium-submission/src/submit/{service.rs:108–149,task.rs:42–56,79–91} 以 PG COALESCE 计算，未见覆盖全局 problem。临时库两赛及练习实际取到的时限/内存/栈分别 1200/512/128、1000/256/128、1000/512/128。只测 SQL，没有投递任务。
- B6 交界：rg 查后端只找到 ContestProblemLimits 注册、TTL 和失效，没找到生产填充或读取。规范 database-and-api:15、需求基线:63 描述独立键，D3 要求失效，提交主规格要求携带有效值。当前数据库直读实现了隔离，但不能声称已有缓存命中。请 Neon 在 B6 确认独立键是缓存时的约束还是必须物化的能力；不要为了命中引入第二套限额真相。B3-独审-01 的失效失败可能保留短时旧榜，不据此推断限额误判；A2-独审-02、B3-独审-03 均不重复计数。
- 排名与统计：D4:78–89 明确计分闭区间 [start,end]，不同于运行阶段 [start,end)；tests/contest_core.rs:288–356 特意计入恰好 end 的提交。排除创建者、本场协作者、sysadmin 后再算一血；名单零提交与非排除的有提交者都入榜。首 AC 前 WA/TLE/MLE/RE/PE 各 20 分，不计 CE/SE/取消/提交失败/中间态，未解不加总罚时，AC 后忽略，按解题数、罚时、末 AC、用户 ID 排序。rank/service.rs:27–35 先查访问再取 15 秒 ContestRank；非冻结榜。统计不走此缓存，01 与缓存删除无关。冷榜也分多条查询，建议随 01 验证赛程和题单并发更新的一致性，本轮未另计已复现问题。
- 公告、名单、答疑状态写入均检查比赛关系、使用事务；答疑先锁比赛再锁线程，选手只在 running 创建与追问；开放线程工作人员可跨改期及赛后回复，关闭均拒绝，参与者和管理侧未读分别维护。见 clarification/service.rs:40–168、reply.rs:11–72。未跑完整在线状态迁移。
- 图片：upload/mod.rs:20–70、upload/service.rs:10–124 按 create 或 update 前缀在 Multipart 前检查；逐块限额、校验图片、UUID 写入、审计返回错误时尝试清理。测试仅直接验证存储/移除，不等于审计失败注入。POST 声明 multipart 二进制 file → 201 JSON ApiResponse_ContestImageDto，与实现一致；通用 GET 沿用 B3-独审-03。

## 验证记录

1. 亲自执行 git status -sb、git rev-parse HEAD、交接 find + sort -z + sha256sum 双层摘要、git diff --check；首尾版本一致，无仓库改动。
2. Rust/Cargo 1.100.1，CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/tmp/rhenium-b5-audit-target；cargo test --manifest-path backend/Cargo.toml -p rhenium-contest --locked：1+8 通过，0 失败、0 忽略；cargo clippy 同 manifest、包，--all-targets --all-features --locked -- -D warnings 和 cargo fmt 同 manifest、包 -- --check 均 exit 0。与 Gemini 报告一致，非全仓门禁。
3. 在 /tmp 以 initdb、pg_ctl 启动 PostgreSQL 18.3，仅私有 Unix 套接字，禁 TCP。首次受沙箱限制，获许后运行；psql 装入 0001，统计双连接对照；追加 0004 后验证两赛一练习。Python 从源文件读取 SQL，PREPARE/EXECUTE 使用固定模拟数据。两次均已停库。未连接部署库。脚本与输出口径见本目录 SQL-repro.md。
4. Python 比较 utoipa 方法/路径和 contracts/openapi.json 的 contest 标签，26 对 26，集合差为空，6 项可选登录；检查图片和赛题 schema。没有重新生成，没有运行真实 Redis、HTTP 全链路、完整报名/鉴权或判题消费、容量压力或攻击性验证，未做漏洞挖掘。静态判断不等同于在线通过。

交还 Neon｜只登记台账，依 e637 收齐十单元后排序。02 的任职前提与 03 的列表字段需协调相关规格；涉及产品选择和跨域契约的修订由 Owner 审批。原消息 msg_e999009949fb。
