# 前端重构执行手册

视觉基线见 [B01.4 实机校准和四组截图](b01-4.md)，样式约定与回归记录见 [B01.5 Tailwind 工程化](b01-5.md)。

1. 从[进度表](progress.md)确认当前批次、待审核内容和已知阻塞。
2. 按[总体方案](roadmap.md)确认依赖、交付边界与验收要求。
3. 在本目录查阅 B00 的页面迁移矩阵、路由表、API 覆盖表、视觉基线和验收清单。业务变化时同步更新对应条目。
4. 每批记录实测结果、未覆盖场景及下一步。审核通过后进入下一批，不把静态盘点记作功能交付。

## 依据

- [旧系统源码](../../../Distributed-OnlineJudge-Vue-main/src/)只读参考。该目录位于 Rhenium 仓库外，单独检出时需放回同级目录。
- [前端标准](../../docs/standards/frontend.md)规定架构，[需求基线](../../docs/schema-and-requirements.md)决定一期取舍。
- [OpenAPI](../../contracts/openapi.json)、[生成类型](../src/api/generated/schema.d.ts)和[路由装配入口](../../backend/apps/rhenium-api/src/main.rs)共同用于核对业务能力。

## B00 交付物

| 文档                                  | 使用方式                                           |
| ------------------------------------- | -------------------------------------------------- |
| [迁移矩阵](migration-matrix.md)       | 从旧路径定位 Vue 源文件、目标页面、操作与缺口      |
| [路由表](route-map.md)                | 按 PageId 注册页面和核对访问范围                   |
| [API 覆盖表](api-coverage.md)         | 按 A 编号核对方法、路径、类型键、Rust 路由及消费者 |
| [经典主题视觉基线](classic-design.md) | 对照原始资源、布局和视觉审核点                     |
| [验收清单](acceptance.md)             | 查看基线检查、回归要求及报告模板                   |

## 批次验收

- [B01 工程基础、经典主题与四组视觉对照](b01.md)

- [B02 登录、注册、会话与访问控制验收](b02.md)
