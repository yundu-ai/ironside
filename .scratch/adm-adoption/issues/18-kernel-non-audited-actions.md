# 18: Kernel 不审计 Action

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 按 ADR-0015 决策 5 为 `ActionDescriptor` 增加 `audit: false`。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 不审计 **Action** 照常执行 **Capability** 检查、递增 **Revision**、通知订阅者，但不写 **Action Log**、不参与回放
- [ ] 需要 **Approval** 的 **Action** 禁止标记为不审计（注册时报错）
- [ ] JSON Schema 契约同步（`ironside-protocol` 的 `--json`/MCP 输出）
- [ ] 离线测试：1000 次不审计 **Action** 后 **Action Log** 长度不变、**Revision** 正确
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
