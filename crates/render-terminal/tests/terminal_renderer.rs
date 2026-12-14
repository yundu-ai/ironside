use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::render::Renderer;
use ironside_core::scene::{Clip, DrawCall, ImageId, PathOp, RenderScene, TransformOp};
use ironside_core::style::{Border, BorderStyle, Color, Overflow, Style};
use ironside_engine::layout::{
    Constraints, FlexAlign, FlexLayout, LayoutMode, LayoutTree, SceneBuilder,
};
use ironside_engine::runtime::{Runtime, WidgetChanges};
use ironside_reactivity::{Signal, signal};
use ironside_render_terminal::{
    ANSI_RESET, TerminalColorMode, TerminalRenderer, TerminalTextMeasurer, encode_bg, encode_fg,
};

// ============================================================================
// Slice 1: Renderer 契约 + 矩形背景、盒线边框与中英文文本渲染
// ============================================================================

#[test]
fn renderer_trait_contract_matches_adr_005_capability_matrix() {
    let renderer = TerminalRenderer::new(20, 10);
    assert_eq!(renderer.name(), "TerminalRenderer");
    assert_eq!(renderer.color_mode(), TerminalColorMode::TrueColor);
    assert_eq!(renderer.buffer().width(), 20);
    assert_eq!(renderer.buffer().height(), 10);
    assert!(renderer.diagnostics().is_empty());

    for feature in [
        "text",
        "container",
        "flex_layout",
        "stack_layout",
        "clip",
        "color_16",
        "color_256",
        "truecolor",
        "keyboard",
        "mouse",
    ] {
        assert!(
            renderer.supports(feature),
            "expected TerminalRenderer to support `{feature}`"
        );
    }

    for unsupported in [
        "image",
        "path",
        "transform",
        "corner_radius",
        "touch",
        "unknown_feature",
    ] {
        assert!(
            !renderer.supports(unsupported),
            "expected TerminalRenderer NOT to support `{unsupported}`"
        );
    }

    let custom = TerminalRenderer::new(10, 4).with_color_mode(TerminalColorMode::Ansi16);
    assert_eq!(custom.color_mode(), TerminalColorMode::Ansi16);

    // Smoke test env-based constructor
    let _env_renderer = TerminalRenderer::from_env(8, 3);
}

#[test]
fn renders_background_rectangles_borders_and_cjk_text_preserving_bg() {
    let mut renderer = TerminalRenderer::new(16, 6);
    let mut scene = RenderScene::new();

    let panel_bg = Color::rgb(20, 30, 40);
    let solid_fg = Color::rgb(100, 180, 255);
    let text_fg = Color::rgb(255, 255, 255);

    // Solid bordered panel with background fill at (0, 0, 12, 4)
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 12.0, 4.0),
        color: panel_bg,
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: solid_fg,
            style: BorderStyle::Solid,
        }),
    });

    // Multi-line ASCII + CJK text inside panel: must preserve panel_bg underneath
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(1.0, 1.0),
        text: "买牛奶!\nTodo OK".to_string(),
        color: text_fg,
        font_size: 14.0,
    });

    // Dashed border-only box (transparent fill) at (12, 0, 4, 3)
    let dashed_fg = Color::rgb(200, 200, 50);
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(12.0, 0.0, 4.0, 3.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: dashed_fg,
            style: BorderStyle::Dashed,
        }),
    });

    // Dotted 4x2 box at (0, 4, 4, 2)
    let dotted_fg = Color::rgb(120, 220, 120);
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 4.0, 4.0, 2.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: dotted_fg,
            style: BorderStyle::Dotted,
        }),
    });

    // Degenerate borders: 1x2 vertical, 3x1 horizontal, 1x1 single cell
    let thin_fg = Color::rgb(220, 120, 220);
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(5.0, 4.0, 1.0, 2.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: thin_fg,
            style: BorderStyle::Solid,
        }),
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(7.0, 4.0, 3.0, 1.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: thin_fg,
            style: BorderStyle::Solid,
        }),
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(11.0, 4.0, 1.0, 1.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: thin_fg,
            style: BorderStyle::Solid,
        }),
    });

    renderer.render(&scene);

    let expected = [
        "┌──────────┐┌┄┄┐",
        "│买牛奶!   │┆  ┆",
        "│Todo OK   │└┄┄┘",
        "└──────────┘    ",
        "┌┈┈┐ │ ─── □    ",
        "└┈┈┘ │          ",
    ]
    .join("\n");
    assert_eq!(renderer.to_plain_text(), expected);

    // Verify colors: border preserves panel_bg, text preserves panel_bg, dashed has no bg.
    let buf = renderer.buffer();
    assert_eq!(buf.get(0, 0).unwrap().fg, Some(solid_fg));
    assert_eq!(buf.get(0, 0).unwrap().bg, Some(panel_bg));
    assert_eq!(buf.get(1, 1).unwrap().ch, '买');
    assert_eq!(buf.get(1, 1).unwrap().fg, Some(text_fg));
    assert_eq!(buf.get(1, 1).unwrap().bg, Some(panel_bg));
    assert!(buf.get(2, 1).unwrap().continuation);
    assert_eq!(buf.get(2, 1).unwrap().bg, Some(panel_bg));
    assert_eq!(buf.get(12, 0).unwrap().fg, Some(dashed_fg));
    assert_eq!(buf.get(12, 0).unwrap().bg, None);
    assert_eq!(buf.get(0, 4).unwrap().fg, Some(dotted_fg));
}

#[test]
fn handles_negative_origin_rects_and_text_safely() {
    let mut renderer = TerminalRenderer::new(8, 3);
    let mut scene = RenderScene::new();

    let bg = Color::rgb(10, 40, 80);
    let border_fg = Color::rgb(200, 200, 200);
    let text_fg = Color::rgb(255, 220, 100);

    // Rect starts at (-2, 0) with width 6 -> logical x in -2..4, visible x in 0..4.
    // Logical left border at x=-2 is off-screen, so col 0 must NOT draw a fake left border.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(-2.0, 0.0, 6.0, 3.0),
        color: bg,
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: border_fg,
            style: BorderStyle::Solid,
        }),
    });

    // Text starting at x = -1 with CJK: '买' spans -1..1 (straddles col 0 -> blank at col 0),
    // '牛' lands at cols 1..3.
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(-1.0, 1.0),
        text: "买牛".to_string(),
        color: text_fg,
        font_size: 14.0,
    });

    // Non-finite rect / text must be ignored safely without panicking.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(f32::NAN, 0.0, 5.0, 2.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(f32::INFINITY, 0.0),
        text: "skip".to_string(),
        color: text_fg,
        font_size: 14.0,
    });

    renderer.render(&scene);

    let expected = ["───┐    ", " 牛│    ", "───┘    "].join("\n");
    assert_eq!(renderer.to_plain_text(), expected);
    assert_eq!(renderer.buffer().get(0, 1).unwrap().bg, Some(bg));
    assert_eq!(renderer.buffer().get(1, 1).unwrap().fg, Some(text_fg));
    assert_eq!(renderer.buffer().get(1, 1).unwrap().bg, Some(bg));
}

// ============================================================================
// Slice 2: Overflow::Clip 裁剪（完整 Runtime → LayoutTree → SceneBuilder → TerminalRenderer）
// ============================================================================

struct ClippedCardPage {
    outer_bg: Color,
    inner_bg: Color,
    overflow_child_bg: Color,
    border_fg: Color,
    text_fg: Color,
}

impl Component for ClippedCardPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            // Clipped viewport at (1, 1), size 9x3 (cols 1..10, rows 1..4)
            WidgetNode::container(vec![
                // Wide CJK line: "买牛奶买面包" (12 cols) overflows 9-col clip;
                // 4 CJK chars fit (8 cols: 1..9), 5th char '面' truncated cleanly to space at col 9.
                WidgetNode::container(vec![WidgetNode::text("买牛奶买面包").with_style(Style {
                    color: Some(self.text_fg),
                    ..Style::empty()
                })])
                .with_style(Style {
                    width: Some(16.0),
                    height: Some(1.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                }),
                // Wide ASCII line: "ABCDEFGHIJKLM" overflows 9-col clip -> "ABCDEFGHI"
                WidgetNode::container(vec![WidgetNode::text("ABCDEFGHIJKLM").with_style(Style {
                    color: Some(self.text_fg),
                    ..Style::empty()
                })])
                .with_style(Style {
                    width: Some(16.0),
                    height: Some(1.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                }),
                // Overflowing bordered child rectangle extending beyond right & bottom clip edges
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(16.0),
                    height: Some(4.0),
                    flex_shrink: Some(0.0),
                    background_color: Some(self.overflow_child_bg),
                    border: Some(Border {
                        width: 1.0,
                        color: self.border_fg,
                        style: BorderStyle::Solid,
                    }),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(9.0),
                height: Some(3.0),
                flex_shrink: Some(0.0),
                background_color: Some(self.inner_bg),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            // Sibling after clipped container proves PopClip restores outer drawing area
            WidgetNode::text("OK").with_style(Style {
                color: Some(self.text_fg),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(14.0),
            height: Some(6.0),
            padding: Some(Insets::all(1.0)),
            background_color: Some(self.outer_bg),
            border: Some(Border {
                width: 1.0,
                color: self.border_fg,
                style: BorderStyle::Solid,
            }),
            ..Style::empty()
        })
    }
}

#[test]
fn overflow_clip_in_full_pipeline_clips_cjk_ascii_and_children_without_corrupting_outer_border() {
    let outer_bg = Color::rgb(15, 25, 35);
    let inner_bg = Color::rgb(30, 50, 70);
    let overflow_child_bg = Color::rgb(160, 40, 40);
    let border_fg = Color::rgb(180, 200, 220);
    let text_fg = Color::white();

    let mut rt = Runtime::new();
    rt.mount(ClippedCardPage {
        outer_bg,
        inner_bg,
        overflow_child_bg,
        border_fg,
        text_fg,
    });
    let tree = rt.widget_tree().expect("mounted widget tree");

    let measurer = TerminalTextMeasurer;
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(14.0, 6.0), &measurer);

    let scene = SceneBuilder::build(tree, &layout);
    let mut renderer = TerminalRenderer::new(14, 6);
    renderer.render(&scene);

    let expected = [
        "┌────────────┐",
        "│买牛奶买    │",
        "│ABCDEFGHI   │",
        "│┌────────   │",
        "│OK          │",
        "└────────────┘",
    ]
    .join("\n");
    assert_eq!(renderer.to_plain_text(), expected);

    let buf = renderer.buffer();
    // Col 9 on row 1 is the clean blank cell left by truncating '面' inside the clip.
    assert_eq!(buf.get(9, 1).unwrap().ch, ' ');
    assert!(!buf.get(9, 1).unwrap().continuation);
    assert_eq!(buf.get(9, 1).unwrap().bg, Some(inner_bg));
    // Col 10 (outside inner clip, inside outer panel) keeps outer_bg — child bg never leaked.
    assert_eq!(buf.get(10, 3).unwrap().bg, Some(outer_bg));
    assert_eq!(buf.get(9, 3).unwrap().bg, Some(overflow_child_bg));
    // Row 4 (below inner clip) kept outer_bg and rendered sibling "OK" after PopClip.
    assert_eq!(buf.get(1, 4).unwrap().ch, 'O');
    assert_eq!(buf.get(1, 4).unwrap().bg, Some(outer_bg));
    // Outer right and bottom border cells remain untouched.
    assert_eq!(buf.get(13, 1).unwrap().ch, '│');
    assert_eq!(buf.get(13, 3).unwrap().ch, '│');
    assert_eq!(buf.get(13, 5).unwrap().ch, '┘');
}

#[test]
fn nested_clips_invalid_clips_and_extra_pop_clip_preserve_clip_stack_invariants() {
    let mut renderer = TerminalRenderer::new(10, 4);
    let mut scene = RenderScene::new();

    let red = Color::rgb(200, 30, 30);
    let green = Color::rgb(30, 200, 30);
    let blue = Color::rgb(30, 80, 220);

    // Outer clip: x in 1..9, y in 0..4
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(1.0, 0.0, 8.0, 4.0),
        corner_radius: 0.0,
    }));
    // Inner clip: x in 3..7, y in 1..3 -> intersection is (3..7, 1..3)
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(3.0, 1.0, 4.0, 2.0),
        corner_radius: 0.0,
    }));
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 10.0, 4.0),
        color: red,
        corner_radius: 0.0,
        border: None,
    });
    // Disjoint / empty inner clip must suppress all drawing inside it
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(8.0, 0.0, 2.0, 2.0),
        corner_radius: 0.0,
    }));
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 10.0, 4.0),
        color: blue,
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopClip);
    // Invalid NaN clip must also suppress all drawing inside it
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(0.0, 0.0, f32::NAN, 2.0),
        corner_radius: 0.0,
    }));
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(3.0, 1.0),
        text: "NOPE".to_string(),
        color: Color::white(),
        font_size: 14.0,
    });
    scene.add_draw_call(DrawCall::PopClip);

    // Pop inner clip -> back to outer (1..9, 0..4)
    scene.add_draw_call(DrawCall::PopClip);
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 0.0),
        text: "0123456789".to_string(),
        color: Color::white(),
        font_size: 14.0,
    });

    // Pop outer clip + extra unmatched PopClip -> full buffer restored safely
    scene.add_draw_call(DrawCall::PopClip);
    scene.add_draw_call(DrawCall::PopClip);
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 3.0, 2.0, 1.0),
        color: green,
        corner_radius: 0.0,
        border: None,
    });

    renderer.render(&scene);

    let buf = renderer.buffer();
    // Row 0 had "0123456789" clipped to outer (1..9) -> " 12345678 "
    assert_eq!(buf.get(0, 0).unwrap().ch, ' ');
    assert_eq!(buf.get(1, 0).unwrap().ch, '1');
    assert_eq!(buf.get(8, 0).unwrap().ch, '8');
    assert_eq!(buf.get(9, 0).unwrap().ch, ' ');
    // Inner intersection (3..7, 1..3) filled with red; outside stays None; "NOPE" and blue suppressed.
    assert_eq!(buf.get(3, 1).unwrap().bg, Some(red));
    assert_eq!(buf.get(3, 1).unwrap().ch, ' ');
    assert_eq!(buf.get(6, 2).unwrap().bg, Some(red));
    assert_eq!(buf.get(2, 1).unwrap().bg, None);
    assert_eq!(buf.get(7, 1).unwrap().bg, None);
    // After unmatched PopClip, green rect draws at (0..2, 3).
    assert_eq!(buf.get(0, 3).unwrap().bg, Some(green));
    assert_eq!(buf.get(1, 3).unwrap().bg, Some(green));
    assert_eq!(buf.get(2, 3).unwrap().bg, None);
}

// ============================================================================
// Slice 3: ADR-005 降级契约（Image / Path / Transform / corner_radius）
// ============================================================================

struct RoundedCardPage;

impl Component for RoundedCardPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text("Card").with_style(Style {
            color: Some(Color::white()),
            ..Style::empty()
        })])
        .with_style(Style {
            width: Some(8.0),
            height: Some(3.0),
            padding: Some(Insets::all(1.0)),
            background_color: Some(Color::rgb(20, 40, 60)),
            border: Some(Border {
                width: 1.0,
                color: Color::rgb(160, 200, 240),
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            ..Style::empty()
        })
    }
}

#[test]
fn degradation_contract_records_diagnostics_in_dev_mode_and_stays_silent_in_production() {
    let mut rt = Runtime::new();
    rt.mount(RoundedCardPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let measurer = TerminalTextMeasurer;
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Constraints::bounded(10.0, 4.0), &measurer);

    let mut scene = SceneBuilder::build(tree, &layout);
    // Append unsupported visual features per ADR-005
    scene
        .transforms
        .push(TransformOp::Translate { x: 2.0, y: 1.0 });
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 4.0, 2.0),
        image_id: ImageId::new(42),
    });
    scene.add_draw_call(DrawCall::Path {
        path: vec![
            PathOp::MoveTo(Point::new(0.0, 0.0)),
            PathOp::LineTo(Point::new(5.0, 2.0)),
            PathOp::ClosePath,
        ],
        color: Color::rgb(255, 0, 0),
        stroke_width: 1.0,
    });

    let expected_frame = ["┌──────┐  ", "│Card  │  ", "└──────┘  ", "          "].join("\n");

    // 1. Development diagnostic mode: records clear degradation diagnostics and still renders square fallback.
    let mut dev_renderer = TerminalRenderer::new(10, 4).with_diagnostics(true);
    dev_renderer.render(&scene);
    assert_eq!(dev_renderer.to_plain_text(), expected_frame);

    let diags = dev_renderer.diagnostics();
    assert_eq!(
        diags.len(),
        4,
        "expected 4 degradation diagnostics, got {diags:?}"
    );
    assert!(
        diags.iter().any(|d| d.contains("Transform")),
        "missing Transform diagnostic: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| d.contains("corner_radius")),
        "missing corner_radius diagnostic: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| d.contains("Image")),
        "missing Image diagnostic: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| d.contains("Path")),
        "missing Path diagnostic: {diags:?}"
    );

    // Re-rendering a clean scene clears previous frame diagnostics.
    let clean_scene = RenderScene::new();
    dev_renderer.render(&clean_scene);
    assert!(dev_renderer.diagnostics().is_empty());

    // 2. Production mode (default false): silent safe degradation with zero diagnostics, identical fallback frame.
    let mut prod_renderer = TerminalRenderer::new(10, 4);
    prod_renderer.render(&scene);
    assert!(prod_renderer.diagnostics().is_empty());
    assert_eq!(prod_renderer.to_plain_text(), expected_frame);
}

// ============================================================================
// Slice 4: ANSI 序列化（16 / 256 / TrueColor）与 Resize 响应式重绘
// ============================================================================

fn strip_ansi_sgr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for esc_ch in chars.by_ref() {
                if esc_ch == 'm' {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[test]
fn to_ansi_string_encodes_all_three_color_modes_without_redundant_escapes_or_cjk_duplication() {
    let mut scene = RenderScene::new();
    let row0_bg = Color::rgb(0, 64, 128);
    let row0_fg = Color::rgb(255, 0, 0);
    let row2_bg = Color::rgb(0, 255, 0);
    let row2_fg = Color::white();

    // Row 0: bg across cols 0..6, CJK "买牛" at cols 1..5, cols 6..8 unstyled
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 6.0, 1.0),
        color: row0_bg,
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(1.0, 0.0),
        text: "买牛".to_string(),
        color: row0_fg,
        font_size: 14.0,
    });
    // Row 1: completely unstyled
    // Row 2: full-row styled background (0..8) with "Hi" at cols 0..2 -> ends with ANSI_RESET
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 2.0, 8.0, 1.0),
        color: row2_bg,
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 2.0),
        text: "Hi".to_string(),
        color: row2_fg,
        font_size: 14.0,
    });

    for mode in [
        TerminalColorMode::Ansi16,
        TerminalColorMode::Ansi256,
        TerminalColorMode::TrueColor,
    ] {
        let mut renderer = TerminalRenderer::new(8, 3).with_color_mode(mode);
        renderer.render(&scene);

        let ansi = renderer.to_ansi_string();
        assert_eq!(
            strip_ansi_sgr(&ansi),
            renderer.to_plain_text(),
            "ANSI stripped output must match plain text in mode {mode:?}"
        );

        let rows: Vec<&str> = ansi.split('\n').collect();
        assert_eq!(rows.len(), 3);

        let expected_row0 = format!(
            "{} {}买牛{}{} {}  ",
            encode_bg(row0_bg, mode),
            encode_fg(row0_fg, mode),
            ANSI_RESET,
            encode_bg(row0_bg, mode),
            ANSI_RESET,
        );
        assert_eq!(rows[0], expected_row0, "row 0 mismatch for mode {mode:?}");

        // Completely unstyled row emits zero SGR escape codes.
        assert_eq!(rows[1], "        ", "row 1 mismatch for mode {mode:?}");

        let expected_row2 = format!(
            "{}{}Hi{}{}      {}",
            encode_fg(row2_fg, mode),
            encode_bg(row2_bg, mode),
            ANSI_RESET,
            encode_bg(row2_bg, mode),
            ANSI_RESET,
        );
        assert_eq!(rows[2], expected_row2, "row 2 mismatch for mode {mode:?}");
    }
}

struct ResponsiveSplitPage {
    status: Signal<String>,
}

impl Component for ResponsiveSplitPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let status = self.status.get();
        let border = Border {
            width: 1.0,
            color: Color::rgb(150, 180, 210),
            style: BorderStyle::Solid,
        };

        WidgetNode::container(vec![
            WidgetNode::text(format!("状态:{status}")).with_style(Style {
                height: Some(1.0),
                flex_shrink: Some(0.0),
                color: Some(Color::white()),
                ..Style::empty()
            }),
            WidgetNode::container(vec![
                WidgetNode::container(vec![WidgetNode::text("左").with_style(Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                })])
                .with_style(Style {
                    flex_grow: Some(1.0),
                    padding: Some(Insets::all(1.0)),
                    border: Some(border),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
                WidgetNode::container(vec![WidgetNode::text("右").with_style(Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                })])
                .with_style(Style {
                    flex_grow: Some(1.0),
                    padding: Some(Insets::all(1.0)),
                    border: Some(border),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    cross_align: FlexAlign::Stretch,
                    ..FlexLayout::row()
                })),
                flex_grow: Some(1.0),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                cross_align: FlexAlign::Stretch,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(1.0)),
            background_color: Some(Color::rgb(15, 20, 30)),
            border: Some(border),
            ..Style::empty()
        })
    }
}

#[test]
fn resize_and_signal_update_rerender_responsive_flex_layout_cleanly() {
    let status = signal("待办".to_string());
    let mut rt = Runtime::new();
    let latest_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let changes_sink = Rc::clone(&latest_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *changes_sink.borrow_mut() = changes.clone();
    });

    rt.mount(ResponsiveSplitPage {
        status: status.clone(),
    });

    let measurer = TerminalTextMeasurer;
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().expect("mounted tree"));

    let mut renderer = TerminalRenderer::new(18, 6);
    layout.compute(Size::new(18.0, 6.0), &measurer);
    let scene = SceneBuilder::build(rt.widget_tree().unwrap(), &layout);
    renderer.render(&scene);

    let expected_18x6 = [
        "┌────────────────┐",
        "│状态:待办       │",
        "│┌──────┐┌──────┐│",
        "││左    ││右    ││",
        "│└──────┘└──────┘│",
        "└────────────────┘",
    ]
    .join("\n");
    assert_eq!(renderer.to_plain_text(), expected_18x6);

    // Reactive Signal update refreshes text in place
    status.set("完成".to_string());
    rt.update();
    let changes = latest_changes.borrow().clone();
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    layout.compute(Size::new(18.0, 6.0), &measurer);
    let updated_scene = SceneBuilder::build(rt.widget_tree().unwrap(), &layout);
    renderer.render(&updated_scene);
    assert!(renderer.to_plain_text().contains("│状态:完成       │"));

    // Resize terminal to 12x6 and re-render responsive split layout cleanly
    renderer.resize(12, 6);
    assert_eq!(renderer.buffer().width(), 12);
    assert_eq!(renderer.buffer().height(), 6);
    layout.compute(Size::new(12.0, 6.0), &measurer);
    let resized_scene = SceneBuilder::build(rt.widget_tree().unwrap(), &layout);
    renderer.render(&resized_scene);

    let expected_12x6 = [
        "┌──────────┐",
        "│状态:完成 │",
        "│┌───┐┌───┐│",
        "││左 ││右 ││",
        "│└───┘└───┘│",
        "└──────────┘",
    ]
    .join("\n");
    assert_eq!(renderer.to_plain_text(), expected_12x6);

    // Zero-sized resize never panics and outputs empty strings.
    renderer.resize(0, 0);
    renderer.render(&resized_scene);
    assert_eq!(renderer.to_plain_text(), "");
    assert_eq!(renderer.to_ansi_string(), "");
}
