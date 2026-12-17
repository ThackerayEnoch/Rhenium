# 前端重构执行手册

本次目标是原地将 React 前端替换为 Vue 3 + PrimeVue，具体决策和批次见[迁移方案](roadmap.md)。按[进度表](progress.md)推进。V00 范围已确认，V01 Vue 基础壳层已实现并待审核；结果见 [V01 报告](v01.md)，范围记录见 [V00 findings](v00-findings.md)。

1. 从[进度表](progress.md)确认当前批次、审核状态和阻塞。
2. 按[总体方案](roadmap.md)复核范围、依赖及验收门槛。
3. 通过[迁移矩阵](migration-matrix.md)、[路由表](route-map.md)、[API 覆盖表](api-coverage.md)、[视觉基线](classic-design.md)和[验收清单](acceptance.md)追踪每个旧流程的决定与证据。
4. 每批记录真实验证结果和差异；不能把旧系统存在页面或 API 方法认作 Rhenium 能力已经可用。

## 依据

- 旧 Vue 源码为仓库外只读参考。当前环境 checkout 位于 `/home/thackerayenoch/桌面/OJ/Distributed-OnlineJudge-master/Distributed-OnlineJudge-Vue-main`；矩阵使用源项目相对路径。其他开发环境需提供同一旧项目 checkout。
- [前端标准](../../docs/standards/frontend.md)定义目标架构；[需求基线](../../docs/schema-and-requirements.md)定义产品取舍。
- [OpenAPI](../../contracts/openapi.json)、生成类型、业务 handler、`build_router` 挂载及相关 OpenSpec 共同核对后端能力。
- 当前 React B01/B02 验收文档是历史实现记录和行为证据，不是 Vue 版验收通过凭据。

## 迁移材料

| 文档                                  | 用途                                              |
| ------------------------------------- | ------------------------------------------------- |
| [迁移矩阵](migration-matrix.md)       | 对照旧文件、目标流程、Rhenium 能力与裁剪/缺口决定 |
| [路由表](route-map.md)                | 追踪旧路由到 Rhenium 页面与权限                   |
| [API 覆盖表](api-coverage.md)         | 对照 OpenAPI 操作、handler、挂载状态及消费者      |
| [classic 视觉基线](classic-design.md) | 参考旧布局、资源和信息层级；允许可用性改进        |
| [验收清单](acceptance.md)             | 每批测试场景、命令与报告模板                      |
| [V01 验收](v01.md)                    | Vue 工程基础与 classic 壳层                       |
| [React 历史验收](b01.md)              | 只作为历史记录，不视为 Vue 已完成                 |
