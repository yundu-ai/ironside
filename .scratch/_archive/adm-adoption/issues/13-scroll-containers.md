# 13: 滚动容器：Overflow::Scroll/Auto 与滚动条

**Phase:** 阶段 2：滚动与覆盖层（缺口 2、4）

**What to build:** 实现可滚动容器。

**Blocked by:** 08, 10

**Status:** done

- [x] `Overflow` 增加 `Scroll`、`Auto`；运行时持有滚动偏移（视图局部状态）
- [x] `Wheel` 由最近的可滚动祖先消费，到边界后继续冒泡
- [x] **Hit Test** 与 **SceneBuilder** 按滚动偏移换算坐标与裁剪
- [x] GPU 滚动条绘制与终端降级
- [x] 焦点移到不可见的子节点时自动滚动到可见（`Runtime::scroll_into_view`）
- [x] 离线测试：注入滚轮，断言偏移、命中目标与 **RenderScene** 裁剪
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/style/layout.rs` 与 `crates/engine/src/layout/taffy_map.rs`：`Overflow` 新增 `Scroll`/`Auto` 及 `clips_children`/`is_scrollable`，映射到 `taffy::Overflow::Scroll`。
- `crates/engine/src/runtime/scroll.rs`：新增 `ScrollOffset`、`Runtime::scroll_offset`/`set_scroll_offset`/`handle_wheel`（最近可滚动祖先消费、到边界继续冒泡）与 `Runtime::scroll_into_view`。
- `crates/engine/src/layout/{hit_test.rs,scene_builder.rs}`：新增 `LayoutTree::hit_test_with_scroll` 与 `SceneBuilder::build_with_state_and_scroll`（`build_for_runtime` 自动传入），按滚动偏移换算命中测试与绘制坐标、施加裁剪并绘制比例滚动条（GPU 与终端均支持）。
- 新增离线测试 `crates/engine/tests/scroll_containers.rs`。
