# 24: 数据表格

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 基于虚拟列表实现数据表格。

**Blocked by:** 14, 16, 21

**Status:** ready-for-agent

- [ ] 表头、点击排序（排序状态为语义状态）
- [ ] 列显隐（Popover）、列宽拖拽（指针捕获）
- [ ] 单选、Shift 连选、Ctrl/Cmd 多选；键盘移动选中行
- [ ] 行右键菜单（覆盖层锚定到指针位置）
- [ ] `Table`/`Row`/`Cell`/`ColumnHeader` 语义适配与终端降级
- [ ] 离线测试：1000 行下的排序、多选、列宽、右键菜单
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
