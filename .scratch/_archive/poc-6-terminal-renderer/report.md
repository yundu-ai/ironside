# POC-6 验收报告（Terminal Cell Renderer + 跨端共享 Todo List）

**日期：** 2026-12-14  
**范围：** `.scratch/poc-6-terminal-renderer/spec.md`（Ticket 01–04 全部完成）  
**运行示例：** `cargo run -p ironside-ui --example todo-list --locked`  
**验证环境：** macOS (`Darwin arm64`)，`rustc 1.100.1 (20ddd0171 2026-11-25)`

---

## 一、ADR-008 POC-6 与 ADR-005 验证项逐项结论

| 验证项 | 结论 | 验证依据 |
| ------ | ---- | -------- |
| **独立 Cell-based `TerminalRenderer`（不依赖 GPU）** | ✅ 通过 | `ironside-render-terminal` 纯内存 `CellBuffer` 与 `TerminalRenderer` 零 GPU 依赖、零 TTY 依赖，实现统一 `Renderer` trait 并直接消费 POC-2 `SceneBuilder` 产出的 `RenderScene`。 |
| **基本文本、容器边框与裁剪正确显示** | ✅ 通过 | 支持矩形背景填充、`Solid`/`Dashed`/`Dotted` 盒线边框与嵌套 `PushClip`/`PopClip` 裁剪栈，裁剪区外单元格保持干净。8 项 `terminal_renderer` 离线集成测试通过。 |
| **中文等宽字符对齐与边界截断** | ✅ 通过 | 基于 `unicode-width 0.2.3` 实现 `TerminalTextMeasurer` 与 `CellBuffer` 双宽字符续格管理：ASCII 占 1 列、CJK 占 2 列，越界/裁剪边缘整字截断留空，覆写半格自动清理配对半格。17 项单元测试通过。 |
| **16 / 256 / TrueColor 三档颜色模式** | ✅ 通过 | `TerminalColorMode` 支持 `COLORTERM`/`TERM` 自动探测与手动指定；`Ansi256` 采用 RGB 欧氏距离在 6×6×6 色立方体与 24 级灰阶中取最优；`to_ansi_string` 按行合并冗余 SGR 序列并正确重置。 |
| **不支持特性的优雅降级（ADR-005 §6）** | ✅ 通过 | 圆角（含矩形与裁剪圆角）降级为直角，`Image`/`Path`/`Transform` 安全忽略不 panic；开发诊断模式（`with_diagnostics(true)`）按帧记录诊断，生产模式默认零分配静默降级。 |
| **焦点管理、键鼠点击命中与 Resize 闭环** | ✅ 通过 | `Runtime` 补齐 `focused_widget`、`set_focus`、`focus_next`/`focus_prev`、`nearest_focusable`、`dispatch_keyboard` 与卸载自动清焦；`TerminalApp` + `crossterm` `TerminalHost`（配 RAII `TtyGuard` panic 恢复终端状态）完整闭环。`focus_management` 4 项 + `terminal_host` 5 项测试通过。 |
| **跨端共享 Todo List 组件与终端可交互示例** | ✅ 通过 | `ironside_ui::todo_app::TodoApp` 仅依赖组件、几何、响应式与样式层（零终端/平台依赖，可直接供 POC-3 桌面 GPU 与 POC-5 移动端复用）；`examples/todo-list.rs` 编译通过，`todo_list_terminal` 端到端离线集成测试验证了英文/中文输入、退格、Enter 与按钮点击添加、点击勾选变色、All/Active/Done 筛选、点击删除与终端 Resize 全流程。 |

---

## 二、与 ADR-005 / ADR-008 / ADR-0010 的差异记录（保留原 ADR 未改写）

1. **与 `ADR-005 §3`（输入与文本细节）的差异**：
   - **鼠标事件范围**：`ADR-005 §3` 标注滚轮与鼠标“完全支持”；POC-6 首批聚焦点击（`MouseEventKind::Down`）驱动 `PointerEvent` 与焦点切换，滚轮（`Scroll*`）与拖拽事件留待引入滚动容器（`Overflow::Scroll`）后补齐。
   - **组合变音字符**：`Cell.ch` 当前以单 `char` 存储，宽字符支持覆盖 ASCII 与中日韩宽字符，多码点 Unicode 组合变音簇（grapheme cluster）留待后续增强。
2. **与 `ADR-005 §6`（开发模式报错行为）与 `ADR-0010`（TTY 依赖）的说明**：
   - 降级诊断通过显式 `TerminalRenderer::with_diagnostics(true)` 收集供开发期检查，默认不 panic 中断渲染。
   - `crossterm` 与 `ironside-runtime` 当前直接位于 `ironside-render-terminal` 依赖中（未拆 feature gate），但核心 `CellBuffer` 与 `TerminalRenderer` 仍零 TTY 依赖且 100% 离线可测。
   - `TerminalHost::run` 为示例易用性默认在 `Esc` / `Ctrl+C` 时退出事件循环。
3. **与 `ADR-008` 全局覆盖率标准**：本机与仓库未安装 `cargo-llvm-cov`/`llvm-cov`，行覆盖率百分比尚未通过工具量化实测，待接入 CI 覆盖率工具时补齐。
