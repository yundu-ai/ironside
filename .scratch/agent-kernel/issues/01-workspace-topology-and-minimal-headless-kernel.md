# 01: 11 包 Workspace 拓扑与最小无头 Agent Kernel 垂直贯通

**What to build:** 完成从 9 包向 11 包五层单向依赖 Workspace 的拓扑演进，并打通第一条纯无头、零图形、零终端、零具体异步运行时绑定的 Sans-I/O 垂直链路：应用开发者可定义最小 **KernelApp**、向 **Agent Kernel** 挂载并产出带稳定 **SemanticKey** 的最小 **Semantic Tree**、提交带 **Actor** 归因的类型化 **Action** 并观察 **Revision** 单调递增。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 新增第 3 层 `ironside-kernel` 与第 4 层 `ironside-protocol` 两个成员 crate 并纳入 Workspace 依赖声明，严格遵守 `ADR-0014` 五层单向依赖与第 4 层零横向依赖约束
- [x] 同步更新仓库架构治理规则文档，确保 11 包五层边界、单文件 ≤ 500 行红线与 `ironside-xtask` 发版干跑校验覆盖全部新旧 crate
- [x] 在 `ironside-core` 定义最小可运行的 **Semantic Tree** 骨架、内部 `NodeId`、声明式 **SemanticKey**、**Actor**、类型化 **Action** 目录/请求/结果及 **Revision** 基础协议类型
- [x] 在 `ironside-kernel` 实现零线程、零系统 I/O、零 `tokio` 依赖的 Sans-I/O 单写者 **Agent Kernel** 与 `KernelApp` 抽象，支持挂载应用、读取当前 **Semantic Tree** 与 **Revision**、顺序执行带 **Actor** 归因的 **Action** 并递增 **Revision**
- [x] 验证仅依赖 `ironside-core` 与 `ironside-kernel` 即可独立构建和运行纯无头测试应用，完全不拉入 Taffy、`wgpu`、`winit`、`crossterm` 或异步网络运行时依赖
- [x] 离线集成测试覆盖最小 **KernelApp** 挂载、重复或非法 **SemanticKey** 拒绝、有效 **Action** 执行递增 **Revision** 与非法 **Action** 返回结构化错误且保持 **Revision** 不变
- [x] 全量 Workspace 质量门禁通过（格式化、三目标平台 `clippy -D warnings`、全量测试与示例构建）

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
