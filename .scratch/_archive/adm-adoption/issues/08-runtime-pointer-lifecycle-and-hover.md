# 08: 运行时指针全生命周期、悬停、指针捕获与 StateStyle

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0016 第 4 节在 `ironside-engine` 运行时实现指针事件分发：`Down`/`Up`/`Move` 冒泡、`Enter`/`Leave` 悬停路径、指针捕获，并让 `StateStyle` 第一次生效。

**Blocked by:** 06

**Status:** done

- [x] `Move` 后对比新旧悬停路径，发送不冒泡的 `Enter`/`Leave`
- [x] `Up`/`Move`/`Wheel`/`ExternalDrop` 按 **Hit Test** 命中目标分发并冒泡
- [x] 指针捕获：`Down` 时请求，之后 `Move`/`Up` 发给捕获者直到 `Up`/`Cancel`
- [x] 运行时维护悬停、按下、聚焦、禁用标志；`Style` 增加 `states: Option<Box<StateStyle>>`，**SceneBuilder** 按标志合并
- [x] 离线测试：注入事件序列，断言事件顺序、捕获行为和 **RenderScene** 中的悬停样式
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/style/style.rs`：`Style` 新增 `states: Option<Box<StateStyle>>`、`WidgetInteractionState` 与 `Style::resolve_for_state`（按 `hovered -> focused -> pressed -> disabled` 顺序叠加）。
- `crates/engine/src/runtime/{pointer.rs,dispatch.rs,runtime.rs}`：新增 `PointerTracker`，实现悬停路径差分与不冒泡的 `Enter`/`Leave`、指针捕获（`capture_pointer`/`release_pointer_capture`/`pointer_capture`）、按下与禁用标志及卸载清理。
- `crates/engine/src/layout/scene_builder.rs`：新增 `SceneBuilder::build_with_state` 与 `SceneBuilder::build_for_runtime`，在绘制阶段按交互状态合并 `StateStyle`。
- 新增离线测试 `crates/engine/tests/pointer_lifecycle_and_state_style.rs`。
