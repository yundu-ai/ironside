# 18: Kernel 不审计 Action

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 按 ADR-0015 决策 5 为 `ActionDescriptor` 增加 `audit: false`。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 不审计 **Action** 照常执行 **Capability** 检查、递增 **Revision**、通知订阅者，但不写 **Action Log**、不参与回放
- [x] 需要 **Approval** 的 **Action** 禁止标记为不审计（注册时报错）
- [x] JSON Schema 契约同步（`ironside-protocol` 的 `--json`/MCP 输出）
- [x] 离线测试：1000 次不审计 **Action** 后 **Action Log** 长度不变、**Revision** 正确
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/agent/mod.rs`：`ActionDescriptor` 新增 `audit: bool`（默认 `true`、`#[serde(default = "default_audit")]`、`with_audit(bool)`），由 `schemars::JsonSchema` 自动同步至 `ironside-protocol` JSON Schema 契约。
- `crates/core/src/agent/governance.rs`：`CapabilityPolicy::requires_approval_for_action` 供内核挂载/打开时校验；`KernelMountError::InvalidActionDescriptor` 在注册时拒绝需要审批的不审计 Action，分发阶段亦做防御校验。
- `crates/kernel/src/kernel/{dispatch,commit}.rs`：`audit == false` 走 `commit_action_without_audit`，正常执行 Capability 校验、递增 `Revision`、计算 RFC 6902 patch 并通知 `KernelHandle` 订阅者，不写入 `Action Log`、不参与回放。
- 新增 `crates/kernel/tests/non_audited_actions.rs`（含 1000 次高频推送、Capability Deny、审批禁止、订阅通知）并在 `crates/protocol/tests/semantic_and_schema_contracts.rs` 校验 `audit` schema 字段。
