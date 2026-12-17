# 32: 过渡动画

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 基于运行时时钟实现样式过渡（悬停、展开收起、进度平滑）。

**Blocked by:** 09, 30

**Status:** done

- [x] 颜色、尺寸、透明度插值与缓动（`Easing::{Linear, EaseIn, EaseOut, EaseInOut}`、`lerp_f32`、`lerp_color`）
- [x] 动画期间按 `next_deadline` 驱动重绘，结束后停止
- [x] 离线测试：推进时钟断言中间帧
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- 新增 `crates/engine/src/runtime/transition.rs`：`Easing`、`TransitionSpec`、`lerp_f32`、`lerp_color` 与 `TransitionManager`，完全基于 Sans-I/O 运行时时钟推进（零线程、零系统时间调用）。
- `Runtime::next_deadline()` 自动合并定时器与活跃过渡动画的 16ms 帧截止时间，动画全部完成后返回 `None` 停止重绘。
- 新增离线测试 `crates/engine/tests/transitions.rs`。
