# 15: 绝对定位与锚定定位函数

**Phase:** 阶段 2：滚动与覆盖层（缺口 2、4）

**What to build:** 按 ADR-0017 决策 1、4 增加绝对定位和锚定定位纯函数。

**Blocked by:** 06

**Status:** done

- [x] `Style` 增加 `position`、`inset`，映射到 Taffy
- [x] `place(anchor_rect, content_size, viewport, placement)`：首选方向、对齐、翻转、平移、超出时收缩
- [x] 离线测试：四个方向、四个角落的翻转与平移用例
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/style/{layout.rs,style.rs,mod.rs}`：新增 `Position::{Relative, Absolute}`，`Style` 新增 `position: Option<Position>` 与 `inset: Option<Insets<Option<f32>>>`（支持单边/多边固定或自动）。
- `crates/engine/src/layout/taffy_map.rs`：将 `position` 与 `inset` 直接映射到 Taffy 0.16。
- `crates/engine/src/layout/placement.rs`：新增纯函数 `place` 及 `Placement`/`PlacementSide`/`PlacementAlign`，实现四方向对齐、主轴溢出翻转、交叉轴平移与超大内容收缩。
- 新增离线测试 `crates/engine/tests/absolute_position_and_placement.rs`。
