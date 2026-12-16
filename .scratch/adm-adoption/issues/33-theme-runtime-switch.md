# 33: 运行时主题切换

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 按 ADR-006 实现主题数据结构与运行时切换（放在 `ironside-core` 纯数据 + 运行时 API）。

**Blocked by:** 25, 30

**Status:** ready-for-agent

- [ ] Design Token、浅色/深色主题、`System` 模式
- [ ] 控件与 `semantic_surface` 的硬编码颜色改为 token
- [ ] 切换时重算样式并重绘，GPU 与终端都生效
- [ ] 离线测试：切换后 **RenderScene** 颜色变化
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
