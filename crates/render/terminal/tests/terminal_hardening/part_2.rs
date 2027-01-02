use super::*;

#[test]
fn vector_graphic_renders_bar_chart_line_chart_and_sparkline_fallbacks() {
    // 1. BarChart fallback: axes + 2 bars of different heights + labels.
    let bar_color = Color::rgb(80, 160, 255);
    let mut bar_scene = RenderScene::new();
    bar_scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 24.0, 8.0),
        data: Arc::new(VectorGraphicData {
            title: "Sales".into(),
            description: Some("1 series, 2 categories".into()),
            view_box: [0.0, 0.0, 240.0, 100.0],
            primitives: vec![
                VectorPrimitive::Line {
                    x1: 30.0,
                    y1: 10.0,
                    x2: 30.0,
                    y2: 80.0,
                    stroke: Some(VectorColor::fixed(Color::rgb(120, 120, 120))),
                    stroke_width: Some(1.0),
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("y-axis".into()),
                },
                VectorPrimitive::Line {
                    x1: 30.0,
                    y1: 80.0,
                    x2: 220.0,
                    y2: 80.0,
                    stroke: Some(VectorColor::fixed(Color::rgb(120, 120, 120))),
                    stroke_width: Some(1.0),
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("x-axis".into()),
                },
                VectorPrimitive::Rect {
                    x: 50.0,
                    y: 50.0,
                    width: 40.0,
                    height: 30.0,
                    rx: None,
                    ry: None,
                    fill: Some(VectorColor::fixed(bar_color)),
                    stroke: None,
                    stroke_width: None,
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("Q1".into()),
                },
                VectorPrimitive::Rect {
                    x: 130.0,
                    y: 15.0,
                    width: 40.0,
                    height: 65.0,
                    rx: None,
                    ry: None,
                    fill: Some(VectorColor::fixed(bar_color)),
                    stroke: None,
                    stroke_width: None,
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("Q2".into()),
                },
                VectorPrimitive::Text {
                    x: 55.0,
                    y: 95.0,
                    content: "Q1".into(),
                    fill: Some(VectorColor::fixed(Color::white())),
                    font_size: Some(10.0),
                },
                VectorPrimitive::Text {
                    x: 135.0,
                    y: 95.0,
                    content: "Q2".into(),
                    fill: Some(VectorColor::fixed(Color::white())),
                    font_size: Some(10.0),
                },
            ],
        }),
        current_color: Color::white(),
    });

    let mut bar_renderer = TerminalRenderer::new(24, 8);
    bar_renderer.render(&bar_scene);
    let bar_plain = bar_renderer.to_plain_text();
    assert!(
        bar_plain.contains('█'),
        "expected block bar in:\n{bar_plain}"
    );
    assert!(bar_plain.contains('│'), "expected y-axis in:\n{bar_plain}");
    assert!(bar_plain.contains('─'), "expected x-axis in:\n{bar_plain}");
    assert!(
        bar_plain.contains("Q1"),
        "expected Q1 label in:\n{bar_plain}"
    );
    assert!(
        bar_plain.contains("Q2"),
        "expected Q2 label in:\n{bar_plain}"
    );

    // 2. LineChart fallback: polyline + data point circles.
    let line_color = Color::rgb(80, 220, 140);
    let mut line_scene = RenderScene::new();
    line_scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 20.0, 6.0),
        data: Arc::new(VectorGraphicData {
            title: "Latency".into(),
            description: None,
            view_box: [0.0, 0.0, 100.0, 100.0],
            primitives: vec![
                VectorPrimitive::Polyline {
                    points: vec![[5.0, 85.0], [50.0, 20.0], [95.0, 75.0]],
                    fill: None,
                    stroke: Some(VectorColor::fixed(line_color)),
                    stroke_width: Some(2.0),
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("p95".into()),
                },
                VectorPrimitive::Circle {
                    cx: 50.0,
                    cy: 20.0,
                    r: 2.0,
                    fill: Some(VectorColor::fixed(line_color)),
                    stroke: None,
                    stroke_width: None,
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: None,
                },
            ],
        }),
        current_color: Color::white(),
    });
    let mut line_renderer = TerminalRenderer::new(20, 6);
    line_renderer.render(&line_scene);
    let line_plain = line_renderer.to_plain_text();
    assert!(
        line_plain.contains('•'),
        "expected plotted point in:\n{line_plain}"
    );
    assert!(
        line_plain.contains('╱') || line_plain.contains('╲') || line_plain.contains('─'),
        "expected line segments in:\n{line_plain}"
    );

    // 3. Single-row compact Sparkline renders ascending block trend.
    let mut spark_scene = RenderScene::new();
    spark_scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 6.0, 1.0),
        data: Arc::new(VectorGraphicData {
            title: "CPU".into(),
            description: None,
            view_box: [0.0, 0.0, 100.0, 100.0],
            primitives: vec![VectorPrimitive::Polyline {
                points: vec![[0.0, 95.0], [50.0, 50.0], [100.0, 5.0]],
                fill: None,
                stroke: Some(VectorColor::fixed(Color::rgb(255, 180, 40))),
                stroke_width: Some(1.5),
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("sparkline".into()),
            }],
        }),
        current_color: Color::white(),
    });
    let mut spark_renderer = TerminalRenderer::new(6, 1);
    spark_renderer.render(&spark_scene);
    let spark_row = spark_renderer.to_plain_text();
    let chars: Vec<char> = spark_row.chars().collect();
    assert_eq!(chars.len(), 6);
    assert!(
        chars[5] > chars[0],
        "expected ascending sparkline blocks, got {spark_row:?}"
    );

    // 4. CircularProgress arc path + empty-primitive title fallback.
    let mut ring_scene = RenderScene::new();
    ring_scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 8.0, 5.0),
        data: Arc::new(VectorGraphicData {
            title: "Progress 50%".into(),
            description: None,
            view_box: [0.0, 0.0, 32.0, 32.0],
            primitives: vec![
                VectorPrimitive::Circle {
                    cx: 16.0,
                    cy: 16.0,
                    r: 14.0,
                    fill: None,
                    stroke: Some(VectorColor::fixed(Color::rgb(90, 90, 90))),
                    stroke_width: Some(3.0),
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("track".into()),
                },
                VectorPrimitive::Path {
                    d: "M 16 2 A 14 14 0 0 1 16 30".into(),
                    fill: None,
                    stroke: Some(VectorColor::fixed(Color::rgb(0, 200, 120))),
                    stroke_width: Some(3.0),
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: Some("50%".into()),
                },
            ],
        }),
        current_color: Color::white(),
    });
    ring_scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(9.0, 0.0, 8.0, 1.0),
        data: Arc::new(VectorGraphicData {
            title: "NoData".into(),
            description: None,
            view_box: [0.0, 0.0, 10.0, 10.0],
            primitives: vec![],
        }),
        current_color: Color::white(),
    });
    let mut ring_renderer = TerminalRenderer::new(18, 5);
    ring_renderer.render(&ring_scene);
    let ring_plain = ring_renderer.to_plain_text();
    assert!(
        ring_plain.contains('○'),
        "expected track ring in:\n{ring_plain}"
    );
    assert!(
        ring_plain.contains('●'),
        "expected progress arc in:\n{ring_plain}"
    );
    assert!(
        ring_plain.contains("NoData"),
        "expected title fallback in:\n{ring_plain}"
    );
}

#[test]
fn consumes_opacity_and_draw_transform_metadata_across_draw_calls() {
    let mut scene = RenderScene::new();

    // 1. Fully hidden draw calls (opacity <= 0.01) must be skipped.
    let hidden_rect = scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 4.0, 1.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 0.0,
        border: None,
    });
    scene.set_opacity(hidden_rect, 0.01);

    let hidden_text = scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 0.0),
        text: "HIDE".into(),
        color: Color::white(),
        font_size: 14.0,
    });
    scene.set_opacity(hidden_text, 0.0);

    // 2. Low-opacity text & bordered rectangle (< 0.5) apply DIM modifier + alpha blend.
    let dim_rect = scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 1.0, 4.0, 1.0),
        color: Color::rgb(200, 100, 50),
        corner_radius: 0.0,
        border: Some(Border {
            width: 1.0,
            color: Color::white(),
            style: BorderStyle::Solid,
        }),
    });
    scene.set_opacity(dim_rect, 0.3);

    let dim_text = scene.add_draw_call(DrawCall::Text {
        position: Point::new(5.0, 1.0),
        text: "DIM".into(),
        color: Color::white(),
        font_size: 14.0,
    });
    scene.set_opacity(dim_text, 0.3);

    // 3. Draw transform translation shifts both rectangles and text.
    let shifted_rect = scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 3.0, 1.0),
        color: Color::rgb(30, 90, 160),
        corner_radius: 0.0,
        border: None,
    });
    scene.set_draw_transform(shifted_rect, Transform::translate(2.0, 2.0));

    let shifted_text = scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 0.0),
        text: "MOV".into(),
        color: Color::white(),
        font_size: 14.0,
    });
    scene.set_draw_transform(shifted_text, Transform::translate(2.0, 2.0));

    // 4. PushLayer opacity propagates to inner draw calls.
    scene.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(0.0, 3.0, 10.0, 1.0),
        opacity: 0.25,
        backdrop_blur: 0.0,
        corner_radius: 0.0,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(0.0, 3.0),
        text: "LAY".into(),
        color: Color::white(),
        font_size: 14.0,
    });
    scene.add_draw_call(DrawCall::PopLayer);

    // 5. Shifted PushClip clips properly at translated origin, and hidden GradientRect skips.
    let hidden_grad = scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(6.0, 0.0, 4.0, 1.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(255, 0, 0),
            end: Color::rgb(0, 0, 255),
        },
        corner_radius: 0.0,
    });
    scene.set_opacity(hidden_grad, 0.0);

    let clip_idx = scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(0.0, 0.0, 2.0, 1.0),
        corner_radius: 0.0,
    }));
    scene.set_draw_transform(clip_idx, Transform::translate(6.0, 2.0));
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(6.0, 2.0),
        text: "CLIP".into(),
        color: Color::white(),
        font_size: 14.0,
    });
    scene.add_draw_call(DrawCall::PopClip);

    let mut renderer = TerminalRenderer::new(10, 4);
    renderer.render(&scene);

    let buf = renderer.buffer();
    // Row 0: completely untouched because both rect, text, and gradient had opacity <= 0.01.
    for col in 0..10 {
        assert_eq!(buf.get(col, 0).unwrap().ch, ' ');
        assert_eq!(buf.get(col, 0).unwrap().bg, None);
    }

    // Row 1: dim border and dim text.
    assert!(buf.get(0, 1).unwrap().modifiers.dim);
    assert_eq!(buf.get(5, 1).unwrap().ch, 'D');
    assert!(buf.get(5, 1).unwrap().modifiers.dim);

    // Row 2: translated rect + text at cols 2..5 and translated clip at cols 6..8 ("CL").
    assert_eq!(buf.get(1, 2).unwrap().bg, None);
    assert_eq!(buf.get(2, 2).unwrap().bg, Some(Color::rgb(30, 90, 160)));
    assert_eq!(buf.get(2, 2).unwrap().ch, 'M');
    assert_eq!(buf.get(3, 2).unwrap().ch, 'O');
    assert_eq!(buf.get(4, 2).unwrap().ch, 'V');
    assert_eq!(buf.get(6, 2).unwrap().ch, 'C');
    assert_eq!(buf.get(7, 2).unwrap().ch, 'L');
    assert_eq!(buf.get(8, 2).unwrap().ch, ' ');

    // Row 3: PushLayer(0.25) propagates DIM to inner text.
    assert_eq!(buf.get(0, 3).unwrap().ch, 'L');
    assert!(buf.get(0, 3).unwrap().modifiers.dim);
}
