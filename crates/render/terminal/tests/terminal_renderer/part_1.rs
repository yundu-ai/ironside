use super::*;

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

    let _env_renderer = TerminalRenderer::from_env(8, 3);
}

#[test]
fn renders_background_rectangles_borders_and_cjk_text_preserving_bg() {
    let mut renderer = TerminalRenderer::new(16, 6);
    let mut scene = RenderScene::new();

    let panel_bg = Color::rgb(20, 30, 40);
    let solid_fg = Color::rgb(100, 180, 255);
    let text_fg = Color::rgb(255, 255, 255);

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

    scene.add_draw_call(DrawCall::Text {
        position: Point::new(1.0, 1.0),
        text: "买牛奶!\nTodo OK".to_string(),
        color: text_fg,
        font_size: 14.0,
    });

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

    scene.add_draw_call(DrawCall::Text {
        position: Point::new(-1.0, 1.0),
        text: "买牛".to_string(),
        color: text_fg,
        font_size: 14.0,
    });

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
    assert_eq!(buf.get(9, 1).unwrap().ch, ' ');
    assert!(!buf.get(9, 1).unwrap().continuation);
    assert_eq!(buf.get(9, 1).unwrap().bg, Some(inner_bg));
    assert_eq!(buf.get(10, 3).unwrap().bg, Some(outer_bg));
    assert_eq!(buf.get(9, 3).unwrap().bg, Some(overflow_child_bg));
    assert_eq!(buf.get(1, 4).unwrap().ch, 'O');
    assert_eq!(buf.get(1, 4).unwrap().bg, Some(outer_bg));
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

    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(1.0, 0.0, 8.0, 4.0),
        corner_radius: 0.0,
    }));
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

    scene.add_draw_call(DrawCall::PopClip);
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 0.0),
        text: "0123456789".to_string(),
        color: Color::white(),
        font_size: 14.0,
    });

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
    assert_eq!(buf.get(0, 0).unwrap().ch, ' ');
    assert_eq!(buf.get(1, 0).unwrap().ch, '1');
    assert_eq!(buf.get(8, 0).unwrap().ch, '8');
    assert_eq!(buf.get(9, 0).unwrap().ch, ' ');
    assert_eq!(buf.get(3, 1).unwrap().bg, Some(red));
    assert_eq!(buf.get(3, 1).unwrap().ch, ' ');
    assert_eq!(buf.get(6, 2).unwrap().bg, Some(red));
    assert_eq!(buf.get(2, 1).unwrap().bg, None);
    assert_eq!(buf.get(7, 1).unwrap().bg, None);
    assert_eq!(buf.get(0, 3).unwrap().bg, Some(green));
    assert_eq!(buf.get(1, 3).unwrap().bg, Some(green));
    assert_eq!(buf.get(2, 3).unwrap().bg, None);
}
