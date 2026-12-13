# 0009: 基础值类型单一归属、自包含带样式 Widget Tree 与共享 SceneBuilder

在 POC-1 之后进入布局（POC-2）和渲染（POC-3 / POC-6）阶段时，我们决定消除基础值类型的跨 crate 重复定义，让 **Widget Tree** 直接携带可选的 **Style**，并由统一的 **SceneBuilder** 把 **Widget Tree** 与 **Computed Geometry** 翻译为 **RenderScene** 供 **GPU Renderer** 和 **Terminal Renderer** 共享。这样既保持 ADR-001 的四层单向数据流，也避免同一视觉属性在桌面与终端两套后端中重复解释。

## 决策细节

1. **基础值类型单一归属**：`Point`、`Size`、`Rect`、`Insets`、`Transform` 唯一归属 `ironside-geometry`；`Color`、`Style`、`Border`、`FontWeight` 与布局样式属性唯一归属 `ironside-style`。`ironside-scene` 直接复用 `ironside-geometry` 与 `ironside-style`，删除重复定义的 `Color`。
2. **自包含的 Widget 快照**：`WidgetNode` 通过可选链式方法 `.with_style(Style)` 附着样式（默认无样式，完全兼容 POC-1 现有调用），实例化后的 `Widget` 快照直接持有可选 `Style`，使下游 **Layout Engine** 与 **SceneBuilder** 仅需消费 `WidgetTree` 快照即可推导布局与绘制清单。
3. **逻辑坐标系**：**Layout Engine** 输入与输出的 **Computed Geometry** 全程采用逻辑坐标（`f32`）。高分屏按 `scale_factor` 在 **GPU Renderer** 中缩放，**Terminal Renderer** 以 `1.0 = 1 Cell` 映射。
4. **共享 RenderScene 枢纽**：引入 **SceneBuilder** 作为唯一翻译层，将 `WidgetTree + ComputedGeometry` 统一产出 **RenderScene**；各后端只消费 **RenderScene**（终端对不支持的圆角、变换等按 ADR-005 降级）。

## Considered Options

- **外部 `HashMap<WidgetId, Style>` 侧表**：保持 `Widget` 纯结构、样式另存独立映射表。放弃原因：下游每次读取快照都要成对传递两份结构并手工保持生命周期同步，增加跨层耦合。
- **Terminal 后端绕过 `RenderScene` 直接读 `WidgetTree`**：减少一次转换。放弃原因：每新增一种视觉属性（背景、边框、裁剪、文本色）都要在 GPU 和 Terminal 两端各写一套语义翻译逻辑，容易漂移。

## Consequences

- `ironside-component` 与 `ironside-widget` 将新增对 `ironside-style`（以及传递依赖 `ironside-geometry`）的轻量纯 Rust 依赖，依赖图保持无环 DAG（`types`/`geometry` → `style` → `component`/`widget`/`scene` → `layout`/`runtime`/`render*`）。
- 现有 `WidgetNode::text(...)` / `WidgetNode::container(...)` 等无样式构造器保持兼容，POC-1 全部既有测试无需修改。
