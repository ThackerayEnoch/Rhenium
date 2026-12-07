# OpenSpec 实战指南：用法、完整示例与底层原理

本文面向 Rhenium 项目的日常开发者，按**“先上手怎么用（附完整端到端示例）→ 再理解为什么这么设计（原理拆解）”**的顺序编写。关于分级审批红线（Level 0～3），可配合查阅 [openspec-workflow.md](../standards/openspec-workflow.md)。

---

## 第一部分：如何使用 OpenSpec 进行开发

### 一、先判断：什么时候需要开 OpenSpec？

不是改一个错别字都要写文档。结合 Rhenium 规范，按改动影响面判断：

| 级别 | 场景举例 | 是否需要 OpenSpec |
| :--- | :--- | :--- |
| **Level 0（微调）** | 修拼写、补注释、纯样式调整 | **不需要**，直接改代码即可 |
| **Level 1（小修）** | 局部内部重构、修一个不改接口契约的小 Bug | **可选**（仅当改动对外可见行为或持久契约时再建） |
| **Level 2（功能开发）** | 新增 API 端点、改数据库表、加新业务流程（如登录、题库筛选） | **必须建立一个 Change**（按功能领域建一个，不要按 Rust/TS 语言拆分） |
| **Level 3（高风险/架构级）** | 登录鉴权机制、判题沙箱隔离、数据库大改、安全边界调整 | **强制建立并先人工审阅**所有规划文件，确认后再动手写代码 |

---

### 二、核心目录一眼看懂

在 `Rhenium/openspec/` 目录下只有四类核心内容：

```text
openspec/
├── config.yaml                  # 全局规则与约束（Agent 生成/修改文档时会自动读取）
├── specs/                       # 【系统现状基线】代表系统此刻“确定具备”的行为
│   └── api-semantics/
│       └── spec.md              # 例如：统一响应信封与鉴权语义基线
└── changes/                     # 【进行中的变更】像 Git 分支一样，互不干扰
    ├── archive/                 # 已完成并合入主规格的历史记录
    └── <your-change-name>/      # 你正在做的一个具体需求（下面举例详解）
```

---

### 三、标准开发 5 步走（附完整实战示例）

假设我们今天要接一个真实需求：**“实现用户登录接口 `/api/auth/login`，支持校验密码、签发会话 Token 并写入 Redis 缓存”**，我们将这次变更命名为 `auth-login-session`。

#### 第 1 步（可选）：先把思路聊透 —— `openspec explore`

当需求边界不清或不确定会波及哪些模块时，先让 AI 帮你“只盘点、不改文件”：

- **你可以对 AI 说**：
  > `openspec explore 我准备做 auth-login-session，梳理一下涉及的 Rust crate、表结构、Redis 键和安全边界。`
- **这一步的产出**：一份清晰的影响面分析（涉及 `rhenium-auth`、`rhenium-user`、`user_account` 表、`RedisKey::AuthSession`、以及不能把内部哈希校验失败细节泄露给客户端等）。

---

#### 第 2 步：立项并生成方案包 —— `openspec propose`

确认方向后，发起提案生成全套规划文档：

- **你可以对 AI 说**：
  > `openspec propose auth-login-session 实现用户账号密码登录、Redis 会话签发与契约同步`

此时目录 `openspec/changes/auth-login-session/` 下会一次性生成以下 **4 个工件**：

##### 示例 1：`proposal.md`（范围说明书：干什么 + 不干什么）

```markdown
# Proposal: auth-login-session

## Context
当前 `rhenium-user` 仅包含占位路由，`rhenium-auth` 已有中间件但缺少正式登录签发入口。

## Scope
- 新增 `POST /api/auth/login` 公开端点（校验用户名/邮箱与密码哈希）。
- 登录成功后签发随机会话 Token 并写入 Redis，响应使用统一 `ApiResponse` 信封。
- 同步生成更新后的 `contracts/openapi.json`、`contracts/ts/` 与前端 `schema.d.ts`。

## Out of Scope
- 本次不包含注册、邮箱验证、OAuth 第三方登录与密码找回流程。
- 不修改现有 `/internal/compile-*` 判题机占位路由。

## Affected Capabilities
- `api-semantics`（补充登录端点的公开/错误响应契约）
- `auth-session`（新增会话生命周期能力规格）
```

##### 示例 2：`specs/<capability>/spec.md`（增量行为规格：Delta Spec）

这是 OpenSpec 最核心的文件——只写**相对现有系统新增或修改的可测试行为（`WHEN / THEN`）**：

```markdown
# auth-session (Delta Spec)

## ADDED Requirements

### Requirement: Valid credentials issue a session token
用户提交正确的用户名/邮箱与密码时，系统 MUST 校验凭证并签发有效期受控的会话标识。

#### Scenario: Successful login with valid password
- **WHEN** 客户端向 `POST /api/auth/login` 提交合法账号与正确密码
- **THEN** 系统返回 HTTP 200 及 `code = "OK"` 的统一响应信封
- **AND** 会话信息写入 Redis 并具备明确 TTL 过期时间

### Requirement: Invalid credentials return a unified unauthorized error
凭证无效或账号被禁用时，系统 MUST 拒绝签发会话且不得暴露具体错误原因（如“密码错”还是“用户不存在”）。

#### Scenario: Login fails with wrong password or unknown user
- **WHEN** 客户端提交不存在的账号或错误密码
- **THEN** 系统返回认证失败错误码与对应 HTTP 状态
- **AND** 响应体不泄露账号是否存在或内部诊断堆栈
```

##### 示例 3：`design.md`（内部技术设计与边界取舍）

```markdown
# Design: auth-login-session

1. **模块划分**：凭证校验逻辑放在 `rhenium-auth` Service 层（便于纯单测），Axum Handler 只负责入参反序列化与响应包装。
2. **并发与阻塞约束**：密码哈希验证（如 Argon2id）属 CPU 密集操作，必须放入 `tokio::task::spawn_blocking`，禁止直接阻塞异步 Worker 线程。
3. **缓存策略**：使用 `CacheClient` 写入会话键并设置 TTL；修改或注销会话时显式失效缓存。
4. **回滚方案**：若前端联调发现字段兼容问题，可通过移除新增路由与还原契约文件安全回退，不涉及不可逆数据库表删除。
```

##### 示例 4：`tasks.md`（可勾选任务清单 + 精确验证命令）

```markdown
# Tasks: auth-login-session

- [ ] 1.1 在 `rhenium-auth` 实现密码校验服务（使用 `spawn_blocking`）及对应单元测试
- [ ] 1.2 在 `rhenium-user` / `rhenium-api` 挂载 `POST /api/auth/login` 并补充 OpenAPI 注解
- [ ] 1.3 运行 `./scripts/rhenium.sh contracts-sync` 更新契约并确认 `git diff` 符合预期
- [ ] 1.4 更新前端登录请求封装并通过 `vp check` / `vp test`

## Verification Commands
- `./scripts/rhenium.sh check`
- `./scripts/rhenium.sh openspec`
- `./scripts/rhenium.sh update`（拉进 Docker 联调验证 `/api/auth/login`）
```

> **中途改主意怎么办？** 直接说 `openspec update change auth-login-session 把登录接口改成支持双因素校验` —— AI 会帮你同步修改这 4 个文件，保持文档彼此一致，不至于改了 `design.md` 忘了改 `tasks.md`。

---

#### 第 3 步：照单编码与容器热更新 —— `openspec apply`

人工审阅 `proposal.md`、`specs/`、`design.md`、`tasks.md` 觉得没问题后，下达执行指令：

- **你可以对 AI 说**：
  > `openspec apply auth-login-session`

AI 会按 `tasks.md` 一步步实施并把做完的条目改成 `- [x]`。期间结合 Rhenium 工具箱（`./scripts/rhenium.sh` 或 Windows 下的 `.\scripts\rhenium.cmd`）联动开发：
1. 后端加完接口后，菜单选 **`4)` 更新 API 契约**，自动把新接口的类型定义导出给前端 `frontend/src/api/generated/schema.d.ts`。
2. 菜单选 **`1)` 一键更新全部业务**（或 `2)` 单编 API 容器），代码自动编译进 Docker 并重启 Nginx/前端，随后就能选 **`8)` 查看 API 日志** 直接联调看效果。

---

#### 第 4 步：代码 + 规范双重验收

全部任务打勾后，在 Rhenium 工具箱运行两道门禁：
1. 选 **`12)` 日常离线快检**（或提交前跑 **`13)` 全栈全面检查流**）：保证 Rust Clippy、单元测试、前后端契约对齐、前端 lint/单测全部通过。
2. 选 **`17)` OpenSpec 严格校验**（等价 `make openspec-check`）：校验所有规格文件的格式、`WHEN/THEN` 场景完整性，确保规格没有语法或结构漏项。

---

#### 第 5 步：合入主规格并归档 —— `openspec archive`

所有测试与校验都通过后，执行收尾：

- **你可以对 AI 说**：
  > `openspec archive auth-login-session`

这一步会自动完成两件事：
1. 把 `changes/auth-login-session/specs/` 中的增量规格（如新建的 `auth-session/spec.md` 以及对 `api-semantics/spec.md` 的补充）**合并进主目录 `openspec/specs/`**，使主规格永久反映系统最新真实行为；
2. 检查 `tasks.md` 是否全部 `[x]`，然后将整个目录归档移动到 `openspec/changes/archive/YYYY-MM-DD-auth-login-session/`。

> **小提示**：如果一个大需求还没全部收尾，但你想先把已经做完的规格提前合入主目录给其他并行任务作参考，可以先说 **`openspec sync auth-login-session`**，它会先同步主规格而不关闭该 Change。

---

### 四、常用命令速查表

除了在对话里直接用 `openspec explore / propose / update / apply / sync / archive` 驱动 AI，你也可以随时用终端检查状态：

| 入口方式 | 作用说明 |
| :--- | :--- |
| 工具箱菜单 **`17)`** / `make openspec-check` | 严格校验所有活动规格与变更（`--all --strict`）并检查归档任务勾选情况 |
| 工具箱菜单 **`18)`** | 一次查看 `openspec doctor`（环境体检）+ `status` + `list`（进行中变更列表） |
| `pnpm exec openspec list` | 列出当前所有未归档的 Change 名称与进度 |
| `pnpm exec openspec status --change <name>` | 查看某个 Change 4 份工件中哪些已生成、哪些还缺前置依赖 |
| `pnpm exec openspec show <name>` | 在终端打印指定 Change 或 Spec 的完整内容 |

---

## 第二部分：OpenSpec 底层设计原理

明白了用法之后，再看 OpenSpec 为什么这样设计。本质上，它是为了解决**软件工程和 AI 辅助编程中两个最头疼的问题**：
1. **上下文易失与失控**：长会话中断、换人或换 Agent 后，AI 只靠聊天历史记不住架构边界，容易“边写边加私货”。
2. **文档必然腐化（Doc Rot）**：传统文档写在 Confluence 或一次性 Markdown 里，代码改了三次，文档一次没改，最后没人信文档。

OpenSpec 用四个并不复杂、但非常严谨的工程机制解开了这两个结：

---

### 1. 双态模型：`Specs（现状快照）` 与 `Changes（增量补丁）` 解耦

OpenSpec 借鉴了版本控制系统的思想，把软件规范拆成两层存储：
- **`openspec/specs/` 是状态快照（Current State）**：只记录已经上线/落地并经验证的系统行为，代表“现在系统是什么样”。
- **`openspec/changes/<name>/` 是变更补丁（Delta Patch）**：每次开发不直接篡改主规格，而是只声明 `ADDED`、`MODIFIED`、`REMOVED` 的增量部分。

**为什么重要？**
- 多人或多任务并行时，改各自 `changes/` 互不锁死；
- 方案没定好、代码没跑通前，脏数据不会污染系统基线 `specs/`；
- 只有最后 `archive` 时，增量才真正合入 `specs/`，保证 **`specs/` 与代码库的真实行为同步演进**。

---

### 2. 工件依赖图（Artifact DAG）强制先收敛再编码

在 `openspec/config.yaml` 中配置的 `schema: spec-driven`，内部实质是一张**有向无环图（DAG）**：

- 第一节点必须是 `proposal`（先界定问题、范围与明确不做什么）；
- 只有有了 `proposal`，才能派生并行的 `specs`（外部行为契约）与 `design`（内部技术方案）；
- 只有 `specs` 与 `design` 就位，才收敛出 `tasks`（一步步可执行的代码清单与测试命令）。

每次运行 `openspec status`，CLI 并不是在做“文本理解”，而是在**遍历这张依赖图**：判断每个节点的文件是否就绪、前置依赖是否齐全。这样就把原本依赖开发者“自觉先设计再写码”的软习惯，变成了工程流程上的结构约束。

---

### 3. “软上下文注入” + “硬静态校验”双层护栏

OpenSpec 不只是一堆指导口号，它把规范约束拆成了两层执行：

1. **软护栏（`openspec/config.yaml` 的上下文注入）**：
   `config.yaml` 中的 `context` 和 per-artifact `rules` 是面向所有 AI Agent 的项目级契约模板。每当 Agent 起草 `proposal`、`specs`、`tasks` 或执行 `apply / archive` 时，都会优先读取这里声明的项目底线（例如 Rhenium 中明确禁止“把未实现的占位接口当成已就绪能力写入规格”、要求保留现有工作区未提交修改等）。
2. **硬护栏（CLI 确定性解析与门禁）**：
   运行 `openspec validate --all --strict` 时，OpenSpec CLI 会按固定语法结构做**确定性校验**（而非让 LLM 自己评价自己）：
   - 核对每条需求是否具备规范的 `### Requirement:` 标题；
   - 核对是否包含可被测试验证的 `#### Scenario:` 与 `WHEN / THEN` 条件断言（防止写出“系统应高可用”这种没法测的空话）；
   - 运行 `openspec validate --archived` 时检查已归档目录的 `tasks.md` 是否存在未完成项 `- [ ]`。
   配合 Rhenium 的工具箱门禁与 CI 工作流，不符合规范结构的变更会在代码合并前直接拦截。

---

### 4. 在 Rhenium 中的层次分工：行为规范 vs 代码契约

在 Rust + TypeScript 强类型工程中，如果什么都往 OpenSpec 里手写，反而会制造重复劳动。Rhenium 采用**分层自治**：

| 层级 | 负责工具 | 管什么内容 | 不管什么内容 |
| :--- | :--- | :--- | :--- |
| **语义与边界层** | **OpenSpec (`openspec/`)** | 业务不变式、接口权限策略（公开 vs 受保护）、状态流转规则、错误语义、非功能红线 | 不手抄 JSON 请求体/响应体字段明细 |
| **数据与接口契约层** | **`gen_openapi` + `ts-rs` + `openapi-typescript`** | 精确的 HTTP 路由、请求 DTO、响应结构体、前端 TypeScript 强类型 (`schema.d.ts`) | 不描述业务权限动机或长流程设计取舍 |

OpenSpec 守住“**做对的事、不越边界**”，自动契约工具守住“**前后端字段一字节不差**”，两套机制在工具箱（`./scripts/rhenium.sh`）里汇合为统一门禁——这正是 Rhenium 既能让 AI 高效迭代、又不会写乱写崩的底层保证。
