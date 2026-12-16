# 34: 富文本段落与可选中只读文本

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 实现富文本段落（粗体、颜色、等宽混排）与可选中、可复制的只读文本。

**Blocked by:** 08, 11, 31

**Status:** ready-for-agent

- [ ] `WidgetNode` 富文本段落（span 列表）与测量、绘制
- [ ] 只读文本的指针拖选、全选与复制
- [ ] 离线测试：选区与复制内容
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
