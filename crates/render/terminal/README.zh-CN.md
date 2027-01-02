# ironside-render-terminal

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的一等公民终端单元格渲染后端，基于 `crossterm` 与 `unicode-width` 构建。

`ironside-render-terminal` 位于 Ironside 工作区架构的**第 4 层**，与 GPU 或桌面窗口宿主零横向依赖。它直接消费 `ironside-engine` 生成的统一 `RenderScene`，同时提供零 TTY 依赖的纯内存单元格渲染器与交互式 `crossterm` 终端宿主。

## 核心能力

- **零 TTY 纯内存 `CellBuffer`**：二维字符网格（`Cell`、`CellBuffer`、`CellRect`），通过 `unicode-width` 精确处理中文/CJK 宽字符占位与边界截断。
- **三档终端色彩编码**：`TerminalColorMode`（`Ansi16`、`Ansi256`、`TrueColor`），支持按 `COLORTERM` / `TERM` 环境变量自动探测（`detect_from_env`）并输出按行去重的 ANSI SGR 转义序列（`encode_fg`、`encode_bg`、`ANSI_RESET`）。
- **消费统一 `RenderScene`（`TerminalRenderer`）**：渲染背景矩形、盒线边框、裁剪区与文本，支持导出无转义纯文本（`to_plain_text`）或完整 ANSI 帧（`to_ansi_string`），并可开启开发期降级诊断（`with_diagnostics`）。
- **单元格级文本测量**：`TerminalTextMeasurer` 以终端列/行单位实现 `ironside_engine::layout::TextMeasurer`。
- **离线协调器与实时 TTY 宿主**：`TerminalApp` 在纯内存中串联 `Runtime` + `LayoutTree` + `SceneBuilder` + `TerminalRenderer`；`TerminalHost` 驱动原始模式 TTY 事件循环、键鼠输入映射（`TerminalInput`、`map_crossterm_event`）以及附着 `AgentKernel` 的外部异步唤醒同步。

## 公开 API

| 符号                                                                  | 职责                                                         |
| --------------------------------------------------------------------- | ------------------------------------------------------------ |
| `TerminalRenderer`                                                    | 面向 `CellBuffer` 的 `Renderer` 实现，支持 ANSI 与纯文本导出 |
| `Cell`、`CellBuffer`、`CellRect`                                      | 纯内存终端字符网格原语                                       |
| `TerminalColorMode`、`encode_fg`、`encode_bg`、`ANSI_RESET`           | 16 色 / 256 色 / TrueColor 能力探测与 SGR 编码               |
| `TerminalTextMeasurer`                                                | 感知 Unicode 显示宽度的 `LayoutTree` 文本测量器              |
| `TerminalApp`、`TerminalHost`、`TerminalInput`、`map_crossterm_event` | 离线终端协调器与 `crossterm` 实时终端宿主                    |

## 使用示例

```rust
use ironside_core::geometry::{Point, Rect};
use ironside_core::render::Renderer;
use ironside_core::scene::{Color, DrawCall, RenderScene};
use ironside_render_terminal::{TerminalColorMode, TerminalRenderer};

let mut scene = RenderScene::new();
scene.add_draw_call(DrawCall::Rectangle {
    rect: Rect::new(0.0, 0.0, 20.0, 3.0),
    color: Color::rgb(24, 32, 48),
    corner_radius: 0.0,
    border: None,
});
scene.add_draw_call(DrawCall::Text {
    position: Point::new(2.0, 1.0),
    text: "Hello, Terminal!".into(),
    color: Color::white(),
    font_size: 14.0,
});

let mut renderer = TerminalRenderer::new(20, 3).with_color_mode(TerminalColorMode::TrueColor);
renderer.render(&scene);

assert!(renderer.to_plain_text().contains("Hello, Terminal!"));
```

## 测试

```bash
cargo test -p ironside-render-terminal --locked
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
