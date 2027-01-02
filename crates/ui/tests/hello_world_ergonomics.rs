use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticRole;
use ironside_engine::layout::SceneBuilder;
use ironside_engine::runtime::{Modifiers, PointerButton, PointerEventKind, PointerType};
use ironside_render_software::SoftwareRenderer;
use ironside_render_terminal::TerminalRenderer;
use ironside_ui::*;
use ironside_widget::{ThemeMode, set_theme_mode};

struct HelloWorldFixture(Signal<usize>);

impl Component for HelloWorldFixture {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let top = row([
            text(format!("Count: {}", self.0.get())).title_md(),
            spacer(),
            primary_button("Increment", self.0.updater(|n| *n += 1)),
        ])
        .items_center()
        .gap(12.0);
        let sub = text("Hello, Ironside! Pure-native light & dark UI.").muted();
        col([top, sub]).surface().p(20.0).gap(12.0)
    }
}

#[test]
fn hello_world_example_is_at_most_25_lines_and_works_interactively_in_light_and_dark() {
    let example_src = include_str!("../examples/hello-world.rs");
    let line_count = example_src.lines().count();
    assert!(
        line_count <= 25,
        "hello-world.rs must stay <= 25 lines (found {line_count})"
    );
    assert!(example_src.contains("run_window("));

    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        set_theme_mode(mode);
        let count = signal(0usize);
        let mut app = DesktopApp::new(HelloWorldFixture(count), Size::new(420.0, 180.0), 1.0);
        let scene0 = SceneBuilder::build_for_runtime(app.runtime(), app.layout()).expect("scene0");
        assert!(scene0.draw_calls.iter().any(|dc| matches!(
            dc,
            ironside_core::scene::DrawCall::Text { text, .. } if text == "Count: 0"
        )));
        let mut term = TerminalRenderer::new(420, 180);
        term.render(&scene0);
        assert!(term.buffer().to_plain_text().contains("Count: 0"));

        let tree = app.runtime().widget_tree().expect("widget tree");
        let mut btn_center = None;
        let mut stack = vec![tree.root_id()];
        while let Some(id) = stack.pop() {
            let Some(w) = tree.get(id) else { continue };
            let is_increment_btn = match w.kind() {
                ironside_core::widget::WidgetKind::Text(t) => t == "Increment",
                _ => w
                    .semantics()
                    .is_some_and(|s| s.role == SemanticRole::Button),
            };
            if is_increment_btn && let Some(g) = app.layout().geometry(id) {
                btn_center = Some((
                    f64::from(g.rect.x + g.rect.width * 0.5),
                    f64::from(g.rect.y + g.rect.height * 0.5),
                ));
                break;
            }
            stack.extend_from_slice(w.children());
        }
        let (bx, by) = btn_center.expect("Increment button geometry");
        app.handle_physical_pointer(
            PointerEventKind::Down,
            bx,
            by,
            PointerButton::Left,
            PointerType::Mouse,
            Modifiers::default(),
        );
        app.handle_physical_pointer(
            PointerEventKind::Up,
            bx,
            by,
            PointerButton::Left,
            PointerType::Mouse,
            Modifiers::default(),
        );
        assert_eq!(count.get(), 1);

        let scene1 = SceneBuilder::build_for_runtime(app.runtime(), app.layout()).expect("scene1");
        let mut sw = SoftwareRenderer::new();
        let px = sw
            .render_to_rgba(&scene1, Size::new(420.0, 180.0), 1.0)
            .expect("render hello world");
        assert!(px.pixels.iter().any(|&b| b != 0));
    }
    set_theme_mode(ThemeMode::Dark);
}
