use ironside_core::geometry::Point;
use ironside_core::render::Renderer;
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::{RenderScene, SceneTextStyle};
use ironside_core::style::{Color, TextModifiers};
use ironside_render_terminal::TerminalRenderer;

#[test]
fn terminal_renderer_renders_rich_text_spans_with_colors_backgrounds_modifiers_and_wrapping() {
    let mut scene = RenderScene::new();
    scene.add_styled_rich_text(
        Point::new(1.0, 1.0),
        vec![
            TextSpan::plain("OK ")
                .bold()
                .color(Color::rgb(34, 197, 94))
                .background(Color::rgb(10, 30, 20)),
            TextSpan::plain("warn")
                .italic()
                .underline()
                .color(Color::rgb(250, 204, 21)),
            TextSpan::plain(" old")
                .dim()
                .strikethrough()
                .color(Color::rgb(180, 180, 180)),
        ],
        Color::white(),
        1.0,
        TextModifiers::NONE,
        SceneTextStyle {
            box_width: Some(8.0),
            ..Default::default()
        },
    );

    let mut term = TerminalRenderer::new(20, 6);
    term.render(&scene);
    let buf = term.buffer();

    let c0 = buf.get(1, 1).unwrap();
    assert_eq!(c0.ch, 'O');
    assert_eq!(c0.fg, Some(Color::rgb(34, 197, 94)));
    assert_eq!(c0.bg, Some(Color::rgb(10, 30, 20)));
    assert!(c0.modifiers.bold);

    let c_warn = buf.get(4, 1).unwrap();
    assert_eq!(c_warn.ch, 'w');
    assert_eq!(c_warn.fg, Some(Color::rgb(250, 204, 21)));
    assert!(c_warn.modifiers.italic && c_warn.modifiers.underline);

    // " old" wraps onto row 2 inside box_width=8.
    let plain = term.to_plain_text();
    let lines: Vec<&str> = plain.lines().collect();
    assert!(lines[1].contains("OK warn"), "row 1: {:?}", lines[1]);
    assert!(lines[2].contains("old"), "row 2: {:?}", lines[2]);
    let c_old = (1..10)
        .filter_map(|x| buf.get(x, 2))
        .find(|c| c.ch == 'o')
        .expect("wrapped 'o' on row 2");
    assert!(c_old.modifiers.dim && c_old.modifiers.strikethrough);
}
