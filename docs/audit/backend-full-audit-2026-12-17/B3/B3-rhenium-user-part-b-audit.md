# Unit B3（`rhenium-user` 子块 B）只读独立审计报告

## 代码终审 · Audit-B3 · 第 1 轮 · FINAL_CHANGES_REQUESTED

审计范围｜Rhenium `master @ d408302feb429ae2f17a086308963c83c4556fef`，Unit B3 核心范围为 `rhenium-user/src/{config,notice,issue,upload}/`、对应 `tests/user_group_b.rs` 和 `Cargo.toml`；按需只读追踪 `CacheClient::invalidate_many`、API 路由装配、存储路径解析和相关 OpenSpec。

版本｜仓库 `/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium`；分支 `master`；HEAD `d408302feb429ae2f17a086308963c83c4556fef`；工作区初始干净。B3 内容快照 SHA-256：`e4afc4aadce189ba97334807ee5b3bf83f668b5422b352463e1fb0b331f3ebc7`。

结论依据｜配置可见性和公告可见性变更依赖一个会吞掉 Redis DEL 错误的 best-effort 缓存失效函数；该错误路径会让已隐藏/撤回的数据继续由公开缓存返回，因此本版本不能通过。

### B3-独审-01 · P1 · Redis 缓存删除失败后，公开配置或已隐藏/删除公告仍会从旧缓存公开返回
- 依据与位置｜`openspec/specs/system-configuration/spec.md` Requirement “Public system configuration endpoint returns only public keys”及管理员更新要求；`openspec/specs/site-notices/spec.md` Requirement “Public notice listing and detail expose only visible announcements”及更新/删除后失效要求。实现位置：`backend/crates/rhenium-user/src/config/service.rs:85-101,109-145`、`notice/service.rs:80-107,109-126,226-290,292-328`；共同缓存边界：`backend/crates/rhenium-infra/src/cache/client.rs:459-470`；相关缓存 TTL：`backend/crates/rhenium-infra/src/cache/keys.rs:144-153`。
- 证据｜静态调用链确认，尚未用真实 Redis 故障注入复现。管理员更新 `system_config.is_public` 或公告 `is_visible`/删除记录后，DB 事务先提交，再调用 `CacheClient::invalidate_many`。该函数先清本地 L1，但 Redis `DEL` 失败时仅 `tracing::warn!`，没有返回错误或让调用方识别失效失败；服务仍报告更新/删除成功。其后 `config::list_public` 和 `notice::list_public`/`get_public` 命中 Redis 即直接返回缓存数据，不再查询 DB 验证当前可见性。对应 key 是有期限但约 10 分钟的缓存（带 15% jitter），所以旧值可能持续公开直到过期；公告详情甚至可在 DB 行已删除/隐藏后仍返回旧详情 200。
- 影响｜当 Redis 可读但针对 DEL 的调用失败、或 Redis 恢复后旧 key 仍存在时，原本撤为私有的系统配置值、已隐藏公告正文或已删除公告详情仍可被匿名访问。可观察结果违反公开端点的可见性约束；短 TTL 限制持续时间但不能构成“更新后只返回当前公开数据”的保证。
- 修正目标｜公开读取必须以数据库已提交的当前可见性/发布版本为准；缓存失效故障不能让已撤回的内容继续公开，也不能让管理 API 将失效失败静默报告为完全成功。
- 参考改进方案｜对配置公开集和公告公开读分别引入与业务写入同一 PostgreSQL 事务递增的持久化 `public_revision`（可按域维护一行版本表）。缓存 key/value 包含该 revision；公开请求先读取当前 DB revision，再仅接受对应版本的 Redis 项，发现旧 revision 就查询 DB 并写入新版本缓存。隐藏/删除及 `is_public` 变更与 revision 更新同事务提交，Redis DEL 仅作回收优化，不承担正确性。这样 Redis DEL 失败留下的旧键不会被读到。主要代价是公开读增加轻量版本查询和迁移；若选择更简单的方案，则可取消这些敏感列表/详情缓存并直接查询 DB，但需评估与当前 OpenSpec 缓存要求的冲突并先修订规格。单纯把 `invalidate_many` 改成返回错误或增加重试仍不足以保证即时安全，因为 DB 已提交且调用方/后续请求仍可能命中旧 key。
- 关闭条件｜为 `system_config` 的公开→私有变更、公告 visible→hidden 及公告删除各补一个 Redis 故障注入集成场景：先预热公开缓存，提交 DB 变更同时令 Redis DEL 失败；随后匿名请求必须立即看不到私有配置/隐藏或已删公告（列表中消失，详情按规格返回 404），而非等 TTL 到期。故障恢复后检查正常公开数据仍能缓存命中，且缓存 revision 与 DB revision 一致。验证必须针对当前公开读路径，不只断言缓存失效函数记录了错误。

验收覆盖｜
- 系统配置公开/管理边界｜公开查询 SQL 限定 `is_public=TRUE`，管理接口通过 `system_config:view/update` 路由门禁；`site.basic`、`auth.policy`、`home.banners` 有严格 DTO/字段校验，未知键要求对象并拒绝 NUL。普通配置变更与审计在同一事务；缓存失效失败的可见性问题见 `B3-独审-01`。
- 公告可见性、排序、状态与审计｜公开查询 SQL 过滤 visible 并按 pinned/priority/created 排序；详情 DB miss 对隐藏条目返回 NotFound；管理路由受 `notice:view/manage` 保护，标题冲突映射与事务审计、更新删除后的缓存失效调用均可见。缓存 DEL 故障时隐藏/删除不会即时反映在公开缓存，见 `B3-独审-01`。
- 工单匿名 `mine` 与所有权/状态机｜匿名 `mine=true` 在执行 SQL 前返回 Unauthorized；列表 SQL 同时应用 visible/owner/manager 条件，详情通过 `can_view_issue` 返回统一 NotFound；作者不可改优先级或重开关闭工单，评论在锁定 issue 后验证访问与关闭状态；管理删除在事务内删 comment/tag/issue 并审计。未确认新增阻塞项（静态检查及既有单测）。
- 上传鉴权、限额与响应｜API 将上传路由单独装配到 authenticated_uploads body-limit 档；站点上传 permission middleware 先于 handler/multipart extractor，avatar/issue 上传的 `CurrentUser` 属于 parts extractor，body `ImageUpload` 后解析；逐 chunk 应用 max_image_bytes、只接受单字段 `file`，使用 UUID 文件名、魔数/MIME/扩展校验；静态读检查类别/文件名/文件边界并二次核对图片格式，返回精确 MIME、nosniff 与缓存头。旧头像提取仅允许本地 avatar 类安全文件名，失败更新会清新上传文件，旧头像删除按规格 best-effort。未发现本单元额外路径穿越问题；不重复计入 `A2-独审-02`（StoragePaths 根目录软链边界）。
- 响应及越权边界｜issue/comment 的可见性及 manager gate 经静态调用链检查；media upload 明确按规格使用公开静态读取路由。未将因缺少在线服务的验证空白臆断为代码缺陷。

验证记录｜
- 亲自运行：`git status --short --branch`、`git rev-parse HEAD` 与交接指定 SHA-256 复核命令；结果为工作区干净、HEAD `d408302...`、快照 `e4afc4aa...`。
- 亲自运行：`CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/tmp/rhenium-b3-audit-target cargo test --manifest-path /home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Rhenium/backend/Cargo.toml -p rhenium-user --locked`；通过：17 单元测试、`admin_routes` 5、`user_admin` 6、`user_core` 9、`user_group_b` 8，合计 **45 passed、5 ignored、0 failed**；doc tests 0。5 项为需 PostgreSQL 的 sysadmin 锁测试。目标目录为 `/tmp`，未修改仓库。
- 亲自运行：`CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/tmp/rhenium-b3-audit-target cargo clippy --manifest-path <repo>/backend/Cargo.toml -p rhenium-user --all-targets --all-features --locked -- -D warnings`；exit 0。
- 未运行：真实 Redis DEL 故障/恢复集成测试、在线 PostgreSQL/Redis 的 Group B 写删与缓存竞态 E2E。故 `B3-独审-01` 的故障触发基于静态确认的 helper 行为与所有公开缓存读取早返路径，未由本轮真实 Redis 复现。
- 审计未修改仓库代码、OpenSpec 或契约；报告写于 bot 报告目录。

复审记录｜—（首轮审计，无历史待关闭编号）。`A2-独审-02` 为已登记的 StoragePaths 根目录软链问题，本报告未重复计数。

交还 Neon｜请按 `B3-独审-01` 评估并组织修复；因推荐方案涉及缓存/数据库边界，按流程经 OpenSpec/迁移审阅后实施。修复后提供 Redis DEL 故障注入证据，确保匿名调用在 DB 可见性撤销后立即不再得到旧缓存内容，再带同一编号提交复审。

## 同轮补证（以此处计数为准）：0 P0 / 3 P1 / 0 P2

对前文“未发现其他阻塞项”作更正。原 `B3-独审-01` 不变，以下两项为独立的业务契约问题。基线、范围、快照均未变，结束时 `master` 落后远端 2 个提交，工作树仍干净。

### B3-独审-02 · P1 · 已知配置的对象约束未得到执行
- 依据与位置｜system-configuration/spec.md:16–21，docs/user-domain-group-b-design.md:191–199；backend/crates/rhenium-user/src/config/service.rs:13–15,39–81,121–127、config/dto.rs:35–65。
- 亲自复验｜在 /tmp 用 rustc --edition 2021 链接本轮 cargo test 生成的 rhenium_user rlib，直接对 JSON Value 调用 validate_system_config_value。site.basic 的 ["OJ",null,null]、auth.policy 的 [true,false]、home.banners 的 [[]] 及 {"items":[["/api/uploads/site/a.png",null,null]]} 均返回 Ok；对照合法站点对象通过、other 的 [] 拒绝。未发请求或写 DB。结构体可按字段位置反序列化，deny_unknown_fields 不保证输入是对象；写入绑定原值，会使按键取值的客户端拿不到命名字段。
- 参考方案与关闭条件｜在分派前要求顶层为对象，横幅 items 中每个元素也须为对象；保留现有类型、未知字段、长度校验。上述四种非对象输入均应 400 ValidationFailed、无写入或成功日志，合法对象原样通过。

### B3-独审-03 · P1 · 图片下载的成功响应被声明为纯文本
- 依据与位置｜docs/standards/database-and-api.md:17–21；backend/crates/rhenium-user/src/upload/mod.rs:54–73、backend/crates/rhenium-infra/src/storage.rs:416–421、contracts/openapi.json:4808–4818。
- 亲自复验｜Python json.load 读取 GET /api/uploads/{category}/{filename} 的 responses.200.content，只有 text/plain、string；已通过的 tests/user_group_b.rs:263–280 实际断言 image/png 与逐字节相同。按契约生成的调用方无法据此选择正确的二进制解码。不是声称前端已出现故障。
- 参考方案与关闭条件｜改 serve 的 utoipa 成功响应，明确 image/jpeg、image/png、image/gif、image/webp 及二进制体；实施方按流程再生成并验证，勿手改产物。契约测试核对四项媒体类型和非文本表示，运行时各格式 MIME 与原字节一致。审计未执行回写。
