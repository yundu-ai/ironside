# 31: Style：字体族、行高、字间距、文本省略号、光标形状

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 补齐文本样式与光标形状。

**Blocked by:** 10

**Status:** done

- [x] 字体族、行高、字间距进入 `Style` 并被 **TextMeasurer** / **SceneBuilder** 消费
- [x] 单行文本省略号（表格单元格，`TextOverflow::Ellipsis` 与 `truncate_with_ellipsis`）
- [x] 光标形状（`CursorShape`）：悬停时由宿主（`WinitHost`）设置系统光标
- [x] 离线测试：测量与省略号截断位置及悬停光标解析
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/style/{style.rs,mod.rs}`：新增 `TextOverflow::{Clip, Ellipsis}`、`CursorShape` 及 `Style::{font_family, line_height, letter_spacing, text_overflow, cursor}`。
- `crates/engine/src/layout/{text.rs,scene_builder.rs}`：新增 `truncate_with_ellipsis` 并在 `SceneBuilder` 中对 `TextOverflow::Ellipsis` 执行单行截断。
- `crates/engine/src/runtime/runtime.rs` 与 `crates/ui/src/desktop_host/{mod.rs,winit_host.rs}`：新增 `Runtime::hovered_cursor()`、`DesktopApp::cursor_shape()` 并在 `WinitHost` 指针移动时同步调用 `window.set_cursor(...)`。
- 新增离线测试 `crates/engine/tests/text_style_and_cursor.rs`。
