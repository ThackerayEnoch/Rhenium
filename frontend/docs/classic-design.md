> **历史基线说明：** 本文及 [B01 报告](b01.md)记录的是旧 Vue 对照 React Classic 的视觉观察。可继续用作旧站视觉证据，但 React 截图和实现不代表 Vue + PrimeVue 交付结果；布局允许为可用性改进。

# Classic 视觉基线

视觉基线见 [B01.4 实机校准和四组截图](b01-4.md)，样式约定与回归记录见 [B01.5 Tailwind 工程化](b01-5.md)。

B00 根据旧站 Vue 模板、样式和原始图片建立基线。B01 用临时副本完成[四组浏览器截图对照](b01.md)。下表保留源码观察和约束，实际渲染差异见验收报告。

## 源码与资源

| 参考                                                                                                                                                                                                                                  | 观察及应用方式                                                                                               |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| [外观默认值](../../../Distributed-OnlineJudge-Vue-main/src/common/views/layout/layout.ts)、[基础样式](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/layout/_core.scss)                                                  | Aura、emerald、默认浅色，根字号 14px，Lato 与 sans-serif 回退。保留紧凑桌面密度，中文以系统字体回退。        |
| [浅色](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/layout/variables/_light.scss)、[深色](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/layout/variables/_dark.scss)                                     | 页面底色 surface 100 / 950，代码背景 900 / 800，卡片亮暗分层。绿色主操作、蓝色链接和章节、公告品牌强调。     |
| [顶部栏](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/layout/_topbar.scss)、[内容区](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/layout/_main.scss)                                                    | 顶栏固定高 4rem，水平边距 2rem，内容顶部 6rem。保留左侧品牌、横向导航、右侧外观和用户操作。窄屏收纳菜单。    |
| [校标](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/ujn.svg)、[欢迎图](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/logo.png)、[站点图标](../../../Distributed-OnlineJudge-Vue-main/public/favicon.ico) | 分别对照顶部品牌、首页横幅和浏览器标签。按实际站点配置显示名称、横幅和页脚，保持图片比例。                   |
| [全局状态色](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/styles.scss)                                                                                                                                                 | WA `#e74c3c`、RE `#9C3DCD`、TLE `#052242`。状态同时显示文字，暗色背景单独核对对比度。                        |
| [断点](../../../Distributed-OnlineJudge-Vue-main/tailwind.config.js)、[响应布局](../../../Distributed-OnlineJudge-Vue-main/src/common/assets/layout/_responsive.scss)                                                                 | 旧断点 576、768、992、1200、1920px，超宽屏 1960px 起主区 1504px 居中。允许适配新布局，重点核对表格与主操作。 |

## 页面检查点

| 页面       | 保留                                                                                   | 允许微调                                             |
| ---------- | -------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| 首页       | 居中欢迎图、公告独立白卡、右对齐日期、页脚                                             | 横幅裁切和卡片间距，避免遮挡品牌                     |
| 登录       | 认证顶栏、居中 max-w-md 卡片、欢迎标题、帮助弹窗、图标输入和整行按钮                   | 提示位置和键盘顺序，去掉缺契约的按钮                 |
| 题库       | 标题搜索、随机题、标签、状态、题号、题名、提交及通过统计                               | 筛选收纳、列宽、分页，隐藏无数据依据的个人标记       |
| 题面与提交 | 旧主栏约 70%，彩色限制标签、蓝色章节、样例、提交和结果弹窗                             | 改善阅读宽度和编辑面积，保留返回题目、记录与赛内榜单 |
| 评测       | 紧凑表格、Run ID、状态、资源、详情与代码区                                             | 长内容滚动和游标翻页                                 |
| 竞赛       | 横向标签、进度、准入提示、榜单及答疑                                                   | 小屏标签滚动，管理操作按权限收纳                     |
| 用户与反馈 | 资料卡、头像、资料及密码分区、反馈筛选、编辑预览与评论                                 | 拆分设置地址，保持资料页可发现性                     |
| 后台       | 固定左栏约 15%，浅色模式白底、深色模式深底，顶部面包屑，右侧独立滚动，列表与编辑对话框 | 侧栏最小宽度、复杂表单分区、超宽表格滚动             |

## 对照记录

以 1440×900 同账号、数据、缩放和明暗模式采集，先比导航、首屏主操作和表格密度，再比字号、间距和状态色。旧站若仍无法运行，记录缺失的截图并以矩阵中的 Vue 链接逐项核对，不用设计稿代替实测。B04 补题面，B05 补编辑与判题，B08 补后台，B12 做全量回归。
