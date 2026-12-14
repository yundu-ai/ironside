# 04: 共享 SceneBuilder（WidgetTree + ComputedGeometry → RenderScene）

**What to build:** 实现 `SceneBuilder`，将 `WidgetTree` 与 `LayoutTree` 算出的 `ComputedGeometry` 统一翻译为与渲染后端无关的 `RenderScene`（包含矩形背景、边框、圆角、矩形裁剪区关联与文本绘制指令），使后续 POC-6（Terminal）与 POC-3（GPU）完全共享同一下游输入。

**Blocked by:** 03

**Status:** done

- [x] 扩展 `RenderScene` / `DrawCall` 使其能清晰表达：带圆角与边框的矩形绘制、文本绘制（逻辑位置、内容、颜色、字号）、以及与绘制指令有序绑定的裁剪栈（如 `PushClip(Clip)` / `PopClip` 或每条指令关联裁剪区域，保证 GPU scissor 与 Terminal 裁剪都能准确还原）
- [x] 实现 `SceneBuilder::build(tree: &WidgetTree, layout: &LayoutTree) -> RenderScene`（保持 crate 依赖无环）：
  - 按前序（父背景先于子节点、同级按声明顺序）产出绘制指令；
  - 有背景色或边框的容器/节点产出对应矩形与边框绘制指令；
  - `Overflow::Clip` 容器在进入子节点前生效裁剪矩形，离开子节点后恢复；
  - `WidgetKind::Text` 产出带全局逻辑位置、文本内容、颜色（含默认色）与字号的 `DrawCall::Text`；
  - `WidgetKind::Empty` 与无视觉样式的纯结构容器不产生冗余绘制指令
- [x] 同步更新现有 `MemoryRenderer` 以适配扩展后的 `RenderScene`（既有测试保持全绿）
- [x] 集成测试覆盖：嵌套容器绘制顺序、背景/边框/圆角透传、`Overflow::Clip` 裁剪区配对、文本样式透传、以及 `Signal` 更新后重新生成的 `RenderScene` 反映新位置与新文案

## Comments

- 已完成实现并通过 9 项 `scene_builder` 集成测试 + 2 项 `MemoryRenderer` 裁剪/边框单元测试（全 workspace 134 passed，clippy `-D warnings` 0 警告）；双轴 code-review 后将 `SceneBuilder` 归口至 `ironside-layout` 保持 `ironside-scene` 纯数据层（契合 ADR-0009 DAG），并补齐文本 `padding` 偏移、透明背景/零宽边框过滤、非法数值兜底与 `hit_test → dispatch_event → SceneBuilder` 闭环测试。
