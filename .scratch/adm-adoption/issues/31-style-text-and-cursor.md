# 31: Style：字体族、行高、字间距、文本省略号、光标形状

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 补齐文本样式与光标形状。

**Blocked by:** 10

**Status:** ready-for-agent

- [ ] 字体族、行高、字间距进入 `Style` 并被 **TextMeasurer** 与 GPU 文本绘制一致消费
- [ ] 单行文本省略号（表格单元格）
- [ ] 光标形状：悬停时由宿主设置系统光标
- [ ] 离线测试：测量与省略号截断位置
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
