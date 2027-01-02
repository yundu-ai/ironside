use super::*;

#[test]
fn empty_diff_frame_allocates_zero_heap_and_incremental_diff_syncs_single_buffer() {
    let mut renderer = TerminalRenderer::new(10, 2);
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 0.0),
        text: "Hello".into(),
        color: Color::white(),
        font_size: 14.0,
    });
    renderer.render(&scene);

    let first = renderer.flush_ansi_diff(true);
    assert!(first.starts_with(ANSI_BSU));
    assert!(first.ends_with(ANSI_ESU));
    assert!(first.contains("Hello"));

    // Unchanged frame must return an unallocated empty String (capacity == 0).
    let unchanged = renderer.flush_ansi_diff(true);
    assert!(unchanged.is_empty());
    assert_eq!(unchanged.capacity(), 0);

    // Cursor-only change emits only cursor update without re-emitting cells.
    scene.set_cursor(SceneCursor {
        position: Point::new(5.0, 0.0),
        shape: CaretShape::Bar,
    });
    renderer.render(&scene);
    let cursor_only = renderer.flush_ansi_diff(true);
    assert!(cursor_only.starts_with(ANSI_BSU));
    assert!(cursor_only.ends_with(ANSI_ESU));
    assert!(cursor_only.contains("\x1b[1;6H"));
    assert!(!cursor_only.contains("Hello"));

    // Next unchanged flush is zero-alloc again.
    let after_cursor = renderer.flush_ansi_diff(true);
    assert_eq!(after_cursor.capacity(), 0);
}

#[test]
fn granular_sgr_off_codes_avoid_blanket_reset_and_shrink_ansi_payload() {
    let bg = Color::rgb(12, 34, 56);
    let fg = Color::rgb(240, 220, 180);

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 12.0, 1.0),
        color: bg,
        corner_radius: 0.0,
        border: None,
    });
    // Segment 1: bold + italic + underline + strikethrough + reverse
    scene.add_styled_text(
        Point::new(0.0, 0.0),
        "AA",
        fg,
        14.0,
        TextModifiers::BOLD
            .union(TextModifiers::ITALIC)
            .union(TextModifiers::UNDERLINE)
            .union(TextModifiers::REVERSE)
            .union(TextModifiers::STRIKETHROUGH),
    );
    // Segment 2: keep bold + fg + bg, turn off italic/underline/reverse/strikethrough
    scene.add_styled_text(Point::new(2.0, 0.0), "BB", fg, 14.0, TextModifiers::BOLD);
    // Segment 3: bold+dim -> dim only (must emit 22;2m)
    scene.add_styled_text(
        Point::new(4.0, 0.0),
        "CC",
        fg,
        14.0,
        TextModifiers::BOLD.union(TextModifiers::DIM),
    );
    scene.add_styled_text(Point::new(6.0, 0.0), "DD", fg, 14.0, TextModifiers::DIM);
    // Segment 4: turn off dim while keeping fg + bg (must emit 22m, no fg/bg re-emission)
    scene.add_styled_text(Point::new(8.0, 0.0), "EE", fg, 14.0, TextModifiers::NONE);

    let mut renderer = TerminalRenderer::new(12, 1).with_color_mode(TerminalColorMode::TrueColor);
    renderer.render(&scene);
    let ansi = renderer.to_ansi_string();

    assert_eq!(strip_ansi_csi(&ansi), renderer.to_plain_text());
    assert!(ansi.contains("\x1b[23;24;27;29m"), "got {ansi:?}");
    assert!(ansi.contains("\x1b[22;2m"), "got {ansi:?}");
    assert!(ansi.contains("\x1b[22m"), "got {ansi:?}");
    assert!(ansi.contains("\x1b[39m"), "got {ansi:?}");

    // TrueColor fg and bg should each be transmitted only once for the entire row!
    assert_eq!(ansi.matches("38;2;240;220;180").count(), 1, "got {ansi:?}");
    assert_eq!(ansi.matches("48;2;12;34;56").count(), 1, "got {ansi:?}");
    // Only the trailing end-of-line reset should use `\x1b[0m`.
    assert_eq!(ansi.matches(ANSI_RESET).count(), 1, "got {ansi:?}");
}

#[test]
fn grapheme_width_stays_synchronized_across_measurer_left_clip_and_ansi_diff() {
    let measurer = TerminalTextMeasurer;
    let text = "🇺🇸❤️👨‍👩‍👧‍👦Z";
    assert_eq!(measurer.measure(text, None, None).width, 7.0);

    // Negative left-clipping: starting at x = -1 straddles the width-2 flag 🇺🇸 at col 0,
    // leaving a single blank space at col 0 and placing ❤️ at cols 1..3, 👨‍👩‍👧‍👦 at 3..5, Z at 5.
    let mut renderer = TerminalRenderer::new(8, 1);
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(-1.0, 0.0),
        text: text.into(),
        color: Color::white(),
        font_size: 14.0,
    });
    renderer.render(&scene);
    assert_eq!(renderer.to_plain_text(), " ❤️👨‍👩‍👧‍👦Z  ");
    assert_eq!(renderer.buffer().get(1, 0).unwrap().display_width(), 2);
    assert!(renderer.buffer().get(2, 0).unwrap().continuation);

    // ANSI diff cursor advancement after a VS16 wide cluster (❤️) and flag (🇺🇸):
    // flush initial blank frame, then draw "🇺🇸❤️Z" and verify contiguous diff advances by 2 cols each.
    let mut diff_renderer = TerminalRenderer::new(8, 1);
    diff_renderer.render(&RenderScene::new());
    let _ = diff_renderer.flush_ansi_diff(false);

    let mut next_scene = RenderScene::new();
    next_scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 0.0),
        text: "🇺🇸❤️Z".into(),
        color: Color::white(),
        font_size: 14.0,
    });
    diff_renderer.render(&next_scene);
    let patch_ansi = diff_renderer.flush_ansi_diff(false);
    // All three contiguous graphemes start at col 1; because display_width() returns 2 for both
    // 🇺🇸 and ❤️, only ONE cursor move `\x1b[1;1H` is emitted (no spurious re-positioning or drift!).
    assert_eq!(
        patch_ansi.matches("\x1b[1;").count(),
        1,
        "got {patch_ansi:?}"
    );
    assert!(patch_ansi.contains("🇺🇸❤️Z"), "got {patch_ansi:?}");
}

#[test]
fn vector_graphic_renders_checkbox_checkmark_in_stroke_color() {
    let tick_color = Color::rgb(255, 250, 240);
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(1.0, 1.0, 3.0, 1.0),
        data: Arc::new(VectorGraphicData {
            title: "[x]".into(),
            description: None,
            view_box: [0.0, 0.0, 12.0, 12.0],
            primitives: vec![VectorPrimitive::Path {
                d: "M 2 6.5 L 5 9.5 L 10 3".into(),
                fill: None,
                stroke: Some(VectorColor::fixed(tick_color)),
                stroke_width: Some(2.0),
                stroke_linecap: Some(StrokeLineCap::Round),
                stroke_linejoin: Some(StrokeLineJoin::Round),
                label: Some("checked".into()),
            }],
        }),
        current_color: Color::white(),
    });

    // Also test a pure geometric checkmark path without semantic title/label.
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(5.0, 1.0, 1.0, 1.0),
        data: Arc::new(VectorGraphicData {
            title: "icon".into(),
            description: None,
            view_box: [0.0, 0.0, 12.0, 12.0],
            primitives: vec![VectorPrimitive::Polyline {
                points: vec![[2.0, 6.0], [5.0, 10.0], [10.0, 2.0]],
                fill: None,
                stroke: Some(VectorColor::fixed(Color::rgb(40, 220, 100))),
                stroke_width: Some(2.0),
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            }],
        }),
        current_color: Color::white(),
    });

    let mut renderer = TerminalRenderer::new(8, 3);
    renderer.render(&scene);
    assert_eq!(renderer.buffer().get(2, 1).unwrap().ch, '✓');
    assert_eq!(renderer.buffer().get(2, 1).unwrap().fg, Some(tick_color));
    assert_eq!(renderer.buffer().get(5, 1).unwrap().ch, '✓');
    assert_eq!(
        renderer.buffer().get(5, 1).unwrap().fg,
        Some(Color::rgb(40, 220, 100))
    );
}
