# 01: 统一基础值类型并在 WidgetNode / Widget 上挂接可选 Style

**What to build:** 消除 `Color`、`Insets`、`Transform` 在多个 crate 之间的重复定义，在 `ironside-style` 中补齐布局样式属性（Flex / Stack 方向与对齐、宽高、最小/最大宽高、padding、margin、gap、flex_grow / flex_shrink、`Overflow::{Visible, Clip}`），并让 `WidgetNode`（通过 `.with_style(Style)`）与实例化后的 `Widget` 快照直接携带可选 `Style`，为布局计算与场景构建提供自包含数据源。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] `Insets` 与 `Transform` 唯一归属 `ironside-geometry`；`ironside-style` 改为依赖并复用 `ironside-geometry`，不再重复定义
- [x] `Color` 唯一归属 `ironside-style`（补充常用构造器如 `black` / `white` / `transparent`）；`ironside-scene` 删除自有 `Color` 并直接复用 `ironside-style::Color`
- [x] `ironside-style` 定义完整的 POC-2 布局与视觉 `Style` 模型：Flex（`Row` / `Column`、主轴/交叉轴对齐、`gap`、`flex_grow`、`flex_shrink`）、Stack（层叠对齐）、尺寸（`width` / `height` / `min_*` / `max_*`）、`padding` / `margin`、`Overflow::{Visible, Clip}`、背景色、前景色、边框、圆角、字号
- [x] `WidgetNode` 提供可选链式方法 `.with_style(Style)`（保持 `WidgetNode::text` / `container` / `placeholder` / `empty` 既有调用签名完全兼容），`Widget` 快照携带 `style(&self) -> Option<&Style>`
- [x] `Runtime` 在挂载与重建（`Reconciler`）中将 `WidgetNode` 的 `Style` 正确传递到 `Widget`，样式变更时内联节点与组件节点都能正确记入 `WidgetChanges::rebuilt`
- [x] crate 依赖图保持无环 DAG（`ironside-reactivity` 仍保持零依赖），`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 与 POC-1 既有 84 项测试全部通过
- [x] 在 `ironside-runtime` 集成测试中覆盖带样式 `WidgetNode` 的挂载、样式更新触发快照与 `WidgetChanges` 更新

## Comments

- 已完成实现并通过全量 93 项测试（含 4 项新增 `styled_widget_tree` 集成测试），全 workspace `clippy -D warnings` 0 警告。
