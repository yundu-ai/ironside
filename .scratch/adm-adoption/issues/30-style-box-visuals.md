# 30: Style：分边边框、分角圆角、阴影、渐变、Grid 布局

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 补齐盒模型视觉与 Grid 布局，并实现 GPU 渲染与终端降级。

**Blocked by:** 15

**Status:** done

- [x] 分边边框、分角圆角、阴影、线性渐变
- [x] Grid 布局映射到 Taffy
- [x] **RenderScene** 扩展、GPU 着色与终端降级（ADR-005）
- [x] 离线测试断言 **RenderScene** 与终端 **CellBuffer**
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/style/{layout.rs,style.rs,mod.rs}`：新增 `GridTrack`/`GridLayout`/`LayoutMode::Grid`、`BorderSides`、`CornerRadii`、`BoxShadow`、`LinearGradient`，并在 `Style` 与 `Style::merge` 中接入。
- `crates/core/src/scene/scene.rs` 与 `crates/engine/src/layout/{taffy_map.rs,scene_builder.rs}`：新增 `DrawCall::BoxShadow` 与 `DrawCall::GradientRect`，`taffy_map.rs` 映射 `LayoutMode::Grid`，`SceneBuilder` 输出阴影、渐变与分边边框。
- `crates/render-gpu/src/renderer/encode.rs`、`crates/engine/src/memory_renderer.rs` 与 `crates/render-terminal/src/renderer/mod.rs`：实现 GPU 多层柔和阴影与线性渐变条带绘制，终端按 ADR-005 忽略阴影并将渐变降级为起始纯色（诊断模式记录）。
- 新增离线测试 `crates/engine/tests/box_visuals_and_grid.rs`。
