# B7 · d408302 · 第 1 轮验证记录

原仓仅执行只读检查。临时测试基于 `git archive HEAD backend db/migrations`，在副本添加 `tests/audit_b7.rs`，未改原版生产代码。private overview/queries.rs 通过 Rust `#[path]` 直接编入临时测试并复用原 DTO；公开 service 直接调用。以下记录把有意复现异常现状与正常回归分开。运行环境 PostgreSQL 18.3，Rust/Cargo 1.100.1。

## 临时 PG

用 `initdb` 创建一次性空集群，`pg_ctl` 仅启用测试目录的私有 Unix socket，禁 TCP。`psql -Xq -v ON_ERROR_STOP=1` 按顺序装入 0001–0004。SQLx 的业务读者和写者使用该测试库，不读取部署连接配置。两次运行使用两个独立测试库，均已停库。

1. 以 today_window(now,480) 为公共窗口。唯一提交为 5。先取 queries::summary，另一语句提交 5→0，再执行 queries::verdicts、languages、hourly、contests。实测 `today accepted: summary=0 verdict=1 language=1 hourly buckets=24`，无活动场次。用可控顺序重现生产 `join!` 允许的交错，不是完整 overview handler 的自然竞态计次。
2. 一条未解决的 api 错误。并发两次 resolve_batch，输入均指定相同的重复 ID。`parallel resolve_batch (1, 0) audits=2`。这是两次请求分别审计，不是同一条被变更两次。给临时 operation_log 加测试约束使下一次审计写失败，调用单条处理请求把状态改回 false，断言请求失败且记录仍为 true；撤去测试约束后单条更改成功。
3. 对原 errors::service::list 传入只查未解决的条件。读取池仅一条连接，使用 SQLx after_release 在第一查询结束后、下一次借出连接前由独立池将该记录标记已解决（一次性同步点）。同一返回对象 `errors list rows=1 flag=false unresolved_count=0`。未改 list 的 SQL。操作日志 size=1、target_type=system_error_log 时 `operation cursor=Some(4) username=None`；夹具无同 ID 账号，符合 LEFT JOIN。
4. 对日志筛选字段的 PostgreSQL 文本兼容性做直接服务调用。含一个嵌入零字符的 trace_id 得 AppError::Internal；同类 error_code（批处理/列表）、target_type（操作记录）经 IntoResponse 返回 `500,500,500`。未将服务调用描述为网络请求。
5. 插入两条数日前创建的中间态记录，一条 updated_at 在 400s 前，另一条刚更新。按生产查询的同一时间谓词、排序及 LIMIT，阈值 300s，仅匹配前者 `[2]`。没有连接 Redis；该项不证明线上 MGET 和监控全链路。

## 日期缓存与存储

- 同一 MonitorRuntime，输入时钟为 2026-12-17 15:59:59 UTC 和 16:00:00 UTC，偏移 +480。today_window 产生的 UTC 窗口起点分别是 2026-12-16 16:00:00、2026-12-17 16:00:00。使用生产 overview_cache.try_get_with 的 offset 键和两个夹具 loader，分别提供 7 和 0，实际返回 7、7。窗口为模拟时钟，两次实际取缓存均在 5s 内；未修改系统时钟。
- 在自有临时目录用普通文件占据预期的 upload 目录位置。直接调用 StoragePaths::measure_usage 和 StorageHealthDto::from，得到 `healthy=true truncated=true`。没有制造真实磁盘卡死；超时传播是静态判断。

## 本地模拟 Judger

`127.0.0.1` 临时端口，NO_PROXY 仅针对该回环测试。`/health` 都返回 HTTP 200，`/metrics/system` 分组返回，使用原 `probe_judger`。不涉及真实 Judger、凭证或部署网络。合法响应的 go_judge_reachable=false 与 Judger HTTP 可达性是不同指标。

| metrics 响应 | reachable | 可用许可 | error |
| --- | --- | --- | --- |
| 合法 data 包络 | true | 6 | None |
| 同一 JSON 加空白至 65,536 字节 | true | 6 | None |
| 65,537 字节 | false | None | judger probe failed |
| 非 JSON 文本 | true | None | None |
| 空正文 | true | None | None |

三个临时测试分别通过观察断言，未并入 20 项正式测试。临时探针第一次编译时超出 Rust 字面量格式宽度，已在探针中改为按长度补空格后运行；项目代码不受影响。临时目录曾遇配额、沙箱套接字限制，改用独立临时数据目录、释放自建测试产物并获准仅在本机复验，失败尝试不计通过。
