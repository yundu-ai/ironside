# ironside-render-terminal

**English** | [简体中文](README.zh-CN.md)

First-class terminal cell rendering backend for the [Ironside](https://github.com/yundu-ai/ironside) framework, powered by `crossterm` and `unicode-width`.

`ironside-render-terminal` sits at **Layer 4** of the Ironside workspace architecture with zero lateral dependencies on GPU or desktop window hosts. It consumes the same renderer-agnostic `RenderScene` produced by `ironside-engine` and provides both a zero-TTY in-memory cell renderer and an interactive `crossterm` host.

## Key Capabilities

- **Zero-TTY in-memory `CellBuffer`**: 2D character grid (`Cell`, `CellBuffer`, `CellRect`) with full Unicode / CJK wide-character width tracking via `unicode-width`.
- **Three-tier terminal color encoding**: `TerminalColorMode` (`Ansi16`, `Ansi256`, `TrueColor`) with automatic detection from `COLORTERM` / `TERM` (`detect_from_env`) and minimal per-row ANSI SGR output (`encode_fg`, `encode_bg`, `ANSI_RESET`).
- **Unified `RenderScene` consumer (`TerminalRenderer`)**: Renders rectangles, box-drawing borders, clips, and text; exports either plain text (`to_plain_text`) or ANSI-escaped frames (`to_ansi_string`), with optional degradation diagnostics (`with_diagnostics`).
- **Cell-aware text measurement**: `TerminalTextMeasurer` implements `ironside_engine::layout::TextMeasurer` in terminal column/row units.
- **Offline coordinator & live TTY host**: `TerminalApp` drives `Runtime` + `LayoutTree` + `SceneBuilder` + `TerminalRenderer` entirely in memory, while `TerminalHost` runs raw-mode TTY event loops with keyboard/mouse mapping (`TerminalInput`, `map_crossterm_event`) and external wakeup channels for attached `AgentKernel` updates.

## Public API

| Symbol                                                                | Role                                                                           |
| --------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `TerminalRenderer`                                                    | `Renderer` implementation targeting `CellBuffer` with ANSI & plain-text export |
| `Cell`, `CellBuffer`, `CellRect`                                      | Pure in-memory terminal character grid primitives                              |
| `TerminalColorMode`, `encode_fg`, `encode_bg`, `ANSI_RESET`           | 16-color / 256-color / TrueColor detection and SGR encoding                    |
| `TerminalTextMeasurer`                                                | Unicode-width-aware text measurer for `LayoutTree`                             |
| `TerminalApp`, `TerminalHost`, `TerminalInput`, `map_crossterm_event` | Headless terminal coordinator and live `crossterm` TTY host                    |

## Usage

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

## Testing

```bash
cargo test -p ironside-render-terminal --locked
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
