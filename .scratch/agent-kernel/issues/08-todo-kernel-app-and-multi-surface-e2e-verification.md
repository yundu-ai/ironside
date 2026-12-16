# 08: 标杆 Todo KernelApp 升级与 Terminal / Desktop GPU / MCP / CLI 多端协同验收闭环

**What to build:** 将仓库既有跨端 Todo List 重构升级为首个 Agent-First **KernelApp** 标杆，用同一个无头 **Agent Kernel** 实例同时驱动终端界面、桌面 GPU 窗口与外部 MCP/CLI Agent 客户端，端到端验证完整人机并发协同、安全审批与确定性回放闭环，完成阶段 1 总验收。

**Blocked by:** `05: 标准 JSON-RPC 2.0 本地 IPC 与 MCP 协议适配器`, `06: 标准化无头 CLI（--json 与退出码契约）`, `07: Semantic Tree 默认渲染映射器、按 SemanticKey 视图覆盖与双端宿主异步唤醒`

**Status:** done

- [x] 将共享 Todo List 重构为零界面依赖的 **KernelApp**：声明完整带 JSON Schema 2020-12 契约的 **Action**（新增、切换完成、编辑标题、删除、批量清理与筛选），输出带稳定 **SemanticKey** 的标准 **Semantic Tree**（含地标、表单、列表、筛选标签与状态提示），并为桌面与终端保留或提供按 **SemanticKey** 定制的清晰视觉体验
- [x] 为标杆 Todo 应用配置默认拒绝 **Capability** 策略：允许授权 Agent 读取与普通写入，将删除或批量清理标记为高风险动作并强制触发原生 **Approval** 挂起；人类聚焦编辑待办输入时自动持有 **EditLease**
- [x] 提供可运行的无头 MCP/CLI 入口及可附着同一内核的终端与桌面 GPU 示例入口，保留既有可运行示例命令体验并确保桌面与终端中英文显示对齐、交互流畅
- [x] 联合 3 层已确认测试 Seam（内存双工 JSON-RPC/MCP/CLI 协议边界 + 离线 `CellBuffer` + 离线 `GpuRenderer` 离屏 RGBA 像素回读）跑通完整端到端协同回归：人类持 **EditLease** 拦截 Agent 冲突修改 → Agent 发起高风险删除触发 **Approval** 挂起并在双端 UI 出现审批单 → 渲染面批准提交 → Terminal `CellBuffer`、GPU 离屏像素与 MCP Resource 三端 **Revision** 及内容完全同步一致 → 导出 NDJSON **Action Log** 离线重放得到等价状态
- [x] 逐项核对 `.scratch/agent-kernel/spec.md` 全部 39 条 User Stories、`ADR-0013` 与 `ADR-0014` 边界，确认阶段 1 全部范围闭环且无契约漂移
- [x] 全量交付门禁通过：`cargo fmt --all -- --check`、三目标平台 `cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build -p ironside-ui --examples --locked` 与 `cargo publish --workspace --dry-run --locked`

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
