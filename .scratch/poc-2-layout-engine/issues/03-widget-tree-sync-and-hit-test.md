# 03: WidgetTree → LayoutTree 同步与坐标 Hit Test 闭环

**What to build:** 实现 `LayoutTree` 从 POC-1 的 `WidgetTree` 全量构建以及基于 `WidgetChanges` 的增量同步，提供基于 `ComputedGeometry` 的坐标命中测试 `hit_test(Point<f32>) -> Option<WidgetId>`（正确处理绘制层叠顺序与 `Overflow::Clip` 裁剪边界），并端到端接通「点击逻辑坐标 → Hit Test 找到目标 `WidgetId` → `Runtime::dispatch_event` 冒泡写 `Signal` → `Runtime::update()` → `LayoutTree` 增量重算」闭环。

**Blocked by:** 02

**Status:** done

- [x] `LayoutTree` 支持从 `&WidgetTree` 同步节点结构与样式，并对 `WidgetChanges`（`added` / `removed` / `rebuilt`）增量增删更新对应 Taffy 节点（无泄漏残留节点）
- [x] 支持对整棵树执行 `compute(&mut self, viewport: Size<f32>, measurer: &dyn TextMeasurer)`，并按 `WidgetId` 查询任意节点的 `ComputedGeometry`
- [x] `WidgetKind::Component` 透明包装节点正确参与布局传导，其子节点布局坐标连续、无错误偏移
- [x] 实现 `LayoutTree::hit_test(&self, tree: &WidgetTree, point: Point<f32>) -> Option<WidgetId>`：
  - 命中点落在节点 `ComputedGeometry` 矩形内；
  - 同级重叠节点（如 `StackLayout`）优先命中后绘制（更靠前视觉层级）的节点；
  - 经过 `Overflow::Clip` 容器时，点落在父容器裁剪矩形外的后代节点不被命中；
  - 点落在视口空白处返回 `None`
- [x] 在 `ironside-layout` 集成测试中完整串起 `Runtime` + `LayoutTree` + `hit_test` + `dispatch_event` + `WidgetChanges` 增量布局更新闭环

## Comments

- 已完成实现并通过 9 项新增集成测试（全 workspace 123 passed，clippy `-D warnings` 0 警告）。
