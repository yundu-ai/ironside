# 05: AgentKernel 宿主桥接装配、跨层端到端闭环验证与仓库质量门禁收口

**What to build:** 在第 5 层应用门面 `crates/ui` 提供将真实 **Agent Kernel** 适配为 `PluginHostBridge` 的薄胶水装配层（保持第 4 层 `crates/plugins` 零额外依赖与零横向依赖），通过跨层端到端集成测试完整贯通「WASM **Plugin** ↔ `PluginHostBridge` ↔ `AgentKernel<TodoKernelApp>`」（涵盖语义观测、**Action** 提交、**Revision** 演进、**Action Log** 归因、**EditLease** 保护与原生 **Approval** 挂起裁决），并收口全仓质量门禁与 CI 验证配置建议。

**Blocked by:** `04: 100% 离线 WASM Component 测试 Seam 与安全隔离全场景集成回归`

**Status:** done

- [x] 在 `crates/ui/Cargo.toml` 增加默认关闭的可选透传特性 `wasm-sandbox = ["ironside-plugins/wasm-sandbox"]`（确保 `ironside-ui` 默认构建及全部 `examples/` 保持零 Wasmtime 增量依赖）
- [x] 在 `crates/ui/src/plugin_bridge.rs`（严格 ≤ 200 行）实现 `KernelPluginBridge<'a, A: KernelApp>`：
  - 实现 `ironside_plugins::api::PluginHostBridge`，将 `observe_summary` / `query_node` / `query_subtree` 委托至 `AgentKernel` 的观测接口
  - 将 `describe_action` / `dispatch_action` 委托至 `AgentKernel::actions` 与 `AgentKernel::dispatch`，完整复用内核 6 步确定性管线
  - 维护插件声明的 **Native View Island** 边界登记表，支持声明与插件停用/卸载/故障时的自动撤销同步
- [x] 在 `crates/ui/tests/plugin_kernel_e2e.rs` 编写跨层端到端集成测试：
  - 默认特性用例：通过 `Static` 插件 + `KernelPluginBridge` 验证与真实 `AgentKernel<TodoKernelApp>` 的语义读取、低风险 `todo.add` 提交（校验 `Revision` 递增与 **Action Log** 记录 `Actor::plugin(...)` 归因）及 `RegistryHandle` 卸载回收
  - `#[cfg(feature = "wasm-sandbox")]` 用例：装载离线生成的合法 WASM Component 插件驱动真实 `AgentKernel<TodoKernelApp>`，端到端验证：
    1. 插件读取 Todo **Semantic Tree** 摘要与节点；
    2. 插件提交已授权 `todo.add` 成功递增 `Revision` 并在 **Action Log** 中准确归因为 `ActorKind::Plugin`；
    3. 当人类用户持有 `EditLease` 编辑某待办节点时，插件尝试修改该节点被内核拦截返回 `lease-conflict`；
    4. 插件提交策略标记为 `RequireApproval` 的高风险动作时，内核返回 `PendingApproval` 回执（WIT `action-result::pending-approval`），经人类在内核裁决 `Approve` 后生效并记入 **Action Log**；
    5. 运行期通过 `AgentKernel::set_policy` 或运行时策略动态撤销插件权限后，后续调用立即被拒绝
- [x] 执行并核验 `ironside-ui` 质量门禁（零错误、零警告、`plugin_bridge.rs` 135 行 ≤ 200、`crates/ui/src/**/*.rs` 全部 ≤ 500 行）：
  - `cargo fmt -p ironside-ui -- --check`
  - `cargo test -p ironside-ui --test plugin_kernel_e2e`（1/1 通过）
  - `cargo test -p ironside-ui --features wasm-sandbox --test plugin_kernel_e2e`（3/3 通过）
  - `cargo clippy -p ironside-ui --all-targets -- -D warnings`
  - `cargo clippy -p ironside-ui --all-targets --features wasm-sandbox -- -D warnings`
  - `cargo clippy -p ironside-ui --all-targets --target x86_64-unknown-linux-gnu -- -D warnings`
  - `cargo clippy -p ironside-ui --all-targets --target x86_64-pc-windows-msvc -- -D warnings`
  - `cargo build -p ironside-ui --examples`
- [ ] 全仓合流后复核 CI `--features wasm-sandbox` 与 `cargo release --dry-run`（不在本任务 `crates/ui` 文件修改边界内）

## Comments

- 本 Issue 不修改第 4 层 `crates/plugins` 的单向依赖边界，所有与 `AgentKernel` 的装配胶水均严格收敛在第 5 层 `crates/ui`。
- 已完成 `crates/ui/Cargo.toml`、`crates/ui/src/plugin_bridge.rs`（135 行）、`crates/ui/src/lib.rs` 与 `crates/ui/tests/plugin_kernel_e2e.rs`（803 行，覆盖 Static 默认特性 1 个闭环用例与 `wasm-sandbox` 真源 `WIT_CONTRACT_SOURCE` 离线编码的 2 个端到端用例，涵盖语义读取、`todo.add` Revision/ActionLog 归因、人类 `EditLease` 冲突、`todo.delete` 原生 `PendingApproval` + 人工 `Approve` 闭环，以及内核/运行时双层动态撤权）。默认构建经 `cargo tree -p ironside-ui -e normal` 确认零 `wasmtime` 依赖。
