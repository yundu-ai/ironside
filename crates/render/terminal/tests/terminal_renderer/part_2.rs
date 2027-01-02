use super::*;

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
    scene
        .transforms
        .push(TransformOp::Translate { x: 2.0, y: 1.0 });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 3.0, 4.0, 1.0),
        color: Color::rgb(40, 40, 60),
        corner_radius: 4.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 4.0, 2.0),
        image_id: ImageId::new(42),
        alt_text: None,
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

    let expected_frame = ["╭──────╮  ", "│Card  │  ", "╰──────╯  ", "          "].join("\n");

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

    let clean_scene = RenderScene::new();
    dev_renderer.render(&clean_scene);
    assert!(dev_renderer.diagnostics().is_empty());

    let mut prod_renderer = TerminalRenderer::new(10, 4);
    prod_renderer.render(&scene);
    assert!(prod_renderer.diagnostics().is_empty());
    assert_eq!(prod_renderer.to_plain_text(), expected_frame);
}

#[test]
fn to_ansi_string_encodes_all_three_color_modes_without_redundant_escapes_or_cjk_duplication() {
    let mut scene = RenderScene::new();
    let row0_bg = Color::rgb(0, 64, 128);
    let row0_fg = Color::rgb(255, 0, 0);
    let row2_bg = Color::rgb(0, 255, 0);
    let row2_fg = Color::white();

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
            "{} {}买牛\x1b[39m {}  ",
            encode_bg(row0_bg, mode),
            encode_fg(row0_fg, mode),
            ANSI_RESET,
        );
        assert_eq!(rows[0], expected_row0, "row 0 mismatch for mode {mode:?}");

        assert_eq!(rows[1], "        ", "row 1 mismatch for mode {mode:?}");

        let expected_row2 = format!(
            "{}{}Hi\x1b[39m      {}",
            encode_fg(row2_fg, mode),
            encode_bg(row2_bg, mode),
            ANSI_RESET,
        );
        assert_eq!(rows[2], expected_row2, "row 2 mismatch for mode {mode:?}");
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

    rt.mount(ResponsiveSplitPage { status });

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

    status.set("完成".to_string());
    rt.update();
    let changes = latest_changes.borrow().clone();
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    layout.compute(Size::new(18.0, 6.0), &measurer);
    let updated_scene = SceneBuilder::build(rt.widget_tree().unwrap(), &layout);
    renderer.render(&updated_scene);
    assert!(renderer.to_plain_text().contains("│状态:完成       │"));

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

    renderer.resize(0, 0);
    renderer.render(&resized_scene);
    assert_eq!(renderer.to_plain_text(), "");
    assert_eq!(renderer.to_ansi_string(), "");
}

#[test]
fn terminal_renderer_records_vector_graphic_degradation_in_diagnostic_mode() {
    use std::sync::Arc;

    use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 6.0, 3.0),
        data: Arc::new(VectorGraphicData {
            title: "Status Icon".into(),
            description: Some("Healthy badge".into()),
            view_box: [0.0, 0.0, 24.0, 24.0],
            primitives: vec![VectorPrimitive::Circle {
                cx: 12.0,
                cy: 12.0,
                r: 10.0,
                fill: Some(Color::rgb(0, 200, 100).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            }],
        }),
        current_color: Color::black(),
    });

    let mut dev = TerminalRenderer::new(10, 4).with_diagnostics(true);
    dev.render(&scene);
    assert_eq!(dev.diagnostics().len(), 1);
    assert!(dev.diagnostics()[0].contains("VectorGraphic"));
    assert!(dev.diagnostics()[0].contains("Status Icon"));

    let mut prod = TerminalRenderer::new(10, 4);
    prod.render(&scene);
    assert!(prod.diagnostics().is_empty());
}

#[test]
fn terminal_renderer_degrades_image_with_alt_text_to_readable_label() {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 12.0, 2.0),
        image_id: ImageId::new(9),
        alt_text: Some("QR Code".into()),
    });

    let mut renderer = TerminalRenderer::new(12, 2).with_diagnostics(true);
    renderer.render(&scene);
    assert!(
        renderer.to_plain_text().contains("[QR Code]"),
        "expected alt-text fallback, got: {:?}",
        renderer.to_plain_text()
    );
    assert!(
        renderer.diagnostics().iter().any(|d| d.contains("Image")),
        "expected Image degradation diagnostic"
    );
}

#[test]
fn renders_rounded_double_thick_borders_thin_rules_gradients_and_sgr_modifiers() {
    use ironside_core::style::{LinearGradient, TextModifiers};

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 4.0, 3.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: Color::white(),
            style: BorderStyle::Rounded,
        }),
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(4.0, 0.0, 4.0, 3.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: Color::white(),
            style: BorderStyle::Double,
        }),
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(8.0, 0.0, 4.0, 3.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: Color::white(),
            style: BorderStyle::Thick,
        }),
    });
    // Left vertical accent stripe (width < 1.0) and horizontal divider (height < 1.0).
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 3.0, 0.5, 2.0),
        color: Color::rgb(96, 210, 255),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(1.0, 3.0, 4.0, 0.5),
        color: Color::rgb(120, 130, 150),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(6.0, 3.0, 6.0, 1.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(0, 0, 0),
            end: Color::rgb(240, 120, 60),
        },
        corner_radius: 0.0,
    });
    scene.add_styled_text(
        Point::new(1.0, 4.0),
        "Bold",
        Color::white(),
        14.0,
        TextModifiers::BOLD.union(TextModifiers::ITALIC),
    );

    let mut renderer = TerminalRenderer::new(12, 5);
    renderer.render(&scene);

    let plain = renderer.to_plain_text();
    let lines: Vec<&str> = plain.lines().collect();
    assert_eq!(lines[0], "╭──╮╔══╗┏━━┓");
    assert_eq!(lines[1], "│  │║  ║┃  ┃");
    assert_eq!(lines[2], "╰──╯╚══╝┗━━┛");
    assert!(lines[3].starts_with("▌──── "));
    assert!(lines[4].starts_with("▌Bold"));

    // Gradient increases monotonically across columns 6..12.
    let g_left = renderer.buffer().get(6, 3).unwrap().bg.unwrap().r;
    let g_right = renderer.buffer().get(11, 3).unwrap().bg.unwrap().r;
    assert!(
        g_right > g_left + 120,
        "expected gradient ramp, got {g_left} -> {g_right}"
    );

    let ansi = renderer.to_ansi_string();
    assert!(
        ansi.contains("\x1b[1;3m"),
        "expected bold+italic SGR in {ansi:?}"
    );
    assert_eq!(strip_ansi_sgr(&ansi), renderer.to_plain_text());
}
