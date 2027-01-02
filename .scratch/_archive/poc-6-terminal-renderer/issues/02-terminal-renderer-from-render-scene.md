# 02: 实现 TerminalRenderer（消费 RenderScene、降级契约与 ANSI 序列化）

**What to build:** 在 `ironside-render-terminal` 中实现 **Terminal Renderer**（实现统一 **Renderer** 协议），消费 POC-2 **SceneBuilder** 产出的 **RenderScene**，将背景矩形、边框、裁剪区与文本绘制到 **CellBuffer**，并按 ADR-005 实现不支持特性的降级与 ANSI 帧字符串输出。

**Blocked by:** `01: 新建 ironside-render-terminal、CellBuffer 与中文宽字符/三档颜色`、POC-2 `04: 共享 SceneBuilder（WidgetTree + ComputedGeometry → RenderScene）`

**Status:** done

- [x] `TerminalRenderer` 实现 `ironside_render::Renderer` trait（`render(&mut self, scene: &RenderScene)`、`name()`、`supports()` 准确反映 ADR-005 能力矩阵）
- [x] 完整映射 `RenderScene` 绘制指令到 `CellBuffer`：
  - 矩形背景填充与直角/Unicode 盒线边框绘制（圆角按 ADR-005 降级为直角）；
  - 裁剪区（`Clip`）严格生效于矩形填充与文本绘制（裁剪区外单元格不被写入）；
  - 文本指令结合 `unicode-width` 与裁剪区正确写入单元格与前景色
- [x] 按 ADR-005 实现降级策略：对不支持的 `Image`、`Path`、`Transform` 在开发诊断模式记录警告/诊断列表，生产模式静默安全降级不 panic
- [x] 提供 `buffer(&self) -> &CellBuffer`、`to_plain_text(&self) -> String`（方便断言纯文本布局）与 `to_ansi_string(&self) -> String`（输出带颜色转义序列的完整终端帧，支持全量或行级最小变更输出）
- [x] 集成测试覆盖：`Runtime` + `LayoutTree(TerminalTextMeasurer)` + `SceneBuilder` + `TerminalRenderer` 联合跑通带边框容器、中文文本、裁剪溢出与颜色模式的离线画面断言

## Comments

- 已完成实现并通过 8 项端到端离线集成测试（全 workspace 159 passed，clippy `-D warnings` 0 警告），并顺带修复了宽字符在裁剪边界截断时残留旧单宽字符的问题。
