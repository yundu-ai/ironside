# 07: Semantic Tree 默认渲染映射器、按 SemanticKey 视图覆盖与双端宿主异步唤醒

**What to build:** 让任意零界面依赖的 **KernelApp** 无需编写额外界面即可同时呈现在桌面 GPU 与终端上，同时支持对任意节点做像素级自定义视图覆写，并让外部 AI Agent 的后台状态变更与挂起审批实时异步唤醒桌面窗口与终端刷新。

**Blocked by:** `04: 按需语义观测、RFC 6902 增量补丁、Action Log 回放与异步 KernelHandle`

**Status:** done

- [x] 在 `ironside-engine` 实现 **Semantic Tree** 到 **Widget Tree** 的通用默认渲染映射器，首批覆盖文档地标、文本、列表、表格、输入框、复选框、按钮、筛选标签、状态通知以及原生 **Approval** 审批交互面板（支持人类一键批准或拒绝）
- [x] 支持按 **SemanticKey** 注册自定义 **Component** 视图覆盖表：命中的节点或子树采用开发者定制视觉组件渲染，未命中部分自动回落默认映射，两者共享同一份内核快照并派发同一套人类 **Actor** 归因的 **Action**
- [x] 渲染面焦点与文本编辑状态自动向 **Agent Kernel** 申请、续约与释放对应 **SemanticKey** 的 **EditLease**，点击、回车与快捷键等界面事件自动翻译为类型化 **Action** 提交至内核
- [x] 在 `ironside-platform` / `ironside-ui` 的桌面宿主补齐基于事件循环代理（`EventLoopProxy`）的外部变更异步唤醒，确保后台 **Revision** 递增或新 **Approval** 到达时桌面窗口主动按需重绘
- [x] 在 `ironside-render-terminal` 的终端宿主补齐输入事件与内核变更通知的多路复用唤醒，确保后台变更到达时终端立即刷新且不阻塞用户输入，异常退出仍可靠恢复终端状态
- [x] 复用仓库既有两大离线 UI 测试 Seam（无 TTY `CellBuffer` 与无显示器 `GpuRenderer` 离屏 RGBA 像素回读），验收默认映射渲染、按 **SemanticKey** 自定义视图覆盖、外部变更触发画面刷新以及渲染面交互触发 **Approval** 裁决
- [x] 全量 Workspace 质量门禁（含 Linux / Windows 交叉 `clippy`）与单文件 ≤ 500 行约束全部通过

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
