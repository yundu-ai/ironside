# 01: 新建 ironside-render-terminal、CellBuffer 与中文宽字符/三档颜色

**What to build:** 在渲染功能域新增终端渲染 crate `ironside-render-terminal`，实现零 TTY 依赖的纯内存二维 **CellBuffer**、基于 `unicode-width` 的中文宽字符与边界安全截断逻辑、终端 **TextMeasurer** 实现以及 16 / 256 / TrueColor 三档颜色模式编码。

**Blocked by:** POC-2 `02: 接入 Taffy 实现 Flex / Stack 布局、ComputedGeometry 与 TextMeasurer`

**Status:** done

- [x] 在渲染功能域新增 `ironside-render-terminal` crate（自动纳入 workspace 成员、继承 workspace lints，按职责拆分为单元格画布、颜色编码、文本测量与导出子模块）
- [x] `CellBuffer` 维护 `width × height` 的 `Cell` 网格（字符、前景色、背景色、续格占位标记），支持 `clear`、`resize`、按坐标读写与安全越界忽略
- [x] 引入 `unicode-width` 精确计算 ASCII（1 格）与中日韩宽字符（2 格）显示宽度：写入双宽字符时正确标记后续续格，覆写续格时清理孤立前半字，接近右边界或裁剪边界放不下整字时整字截断留空不花屏
- [x] 实现 `TerminalTextMeasurer`（实现 `ironside_layout::TextMeasurer`），以 `1.0 = 1 Cell` 精确测量单行与按 `max_width` 自动折行（含中文宽字符）的逻辑宽高
- [x] 实现 `TerminalColorMode::{Ansi16, Ansi256, TrueColor}`，支持按环境变量（`COLORTERM` / `TERM`）探测并支持构造时手动指定，提供 `Color → ANSI 转义码` 编码函数
- [x] 纯离线单元测试覆盖：ASCII 与中文混排对齐、边界截断、覆写双宽字符清理、三档颜色转义码输出与 `TerminalTextMeasurer` 折行测量

## Comments

- 已完成实现并通过 17 项离线单元测试（全 workspace 151 passed，clippy `-D warnings` 0 警告）。
