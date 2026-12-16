# 15: 绝对定位与锚定定位函数

**Phase:** 阶段 2：滚动与覆盖层（缺口 2、4）

**What to build:** 按 ADR-0017 决策 1、4 增加绝对定位和锚定定位纯函数。

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] `Style` 增加 `position`、`inset`，映射到 Taffy
- [ ] `place(anchor_rect, content_size, viewport, placement)`：首选方向、对齐、翻转、平移、超出时收缩
- [ ] 离线测试：四个方向、四个角落的翻转与平移用例
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
