use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode};
use ironside_core::geometry::{Point, Size};
use ironside_core::render::Renderer;
use ironside_core::style::{Color, Style};
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_render_terminal::{TerminalRenderer, TerminalTextMeasurer};

struct TerminalOverlayPage;

impl Component for TerminalOverlayPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("BASE_LAYER").with_style(Style {
                color: Some(Color::white()),
                ..Style::empty()
            }),
            WidgetNode::overlay(
                OverlaySpec::menu(Point::new(0.0, 0.0)),
                WidgetNode::container(vec![WidgetNode::text("MID_OV").with_style(Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                })])
                .with_style(Style {
                    width: Some(8.0),
                    height: Some(1.0),
                    background_color: Some(Color::rgb(20, 40, 80)),
                    ..Style::empty()
                }),
            ),
            WidgetNode::overlay(
                OverlaySpec::menu(Point::new(0.0, 0.0)),
                WidgetNode::container(vec![WidgetNode::text("TOP").with_style(Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                })])
                .with_style(Style {
                    width: Some(3.0),
                    height: Some(1.0),
                    background_color: Some(Color::rgb(120, 30, 30)),
                    ..Style::empty()
                }),
            ),
        ])
        .with_style(Style {
            width: Some(12.0),
            height: Some(2.0),
            ..Style::empty()
        })
    }
}

#[test]
fn terminal_renderer_paints_overlay_stack_in_order_to_cell_buffer() {
    let mut rt = Runtime::new();
    rt.mount(TerminalOverlayPage);
    let tree = rt.widget_tree().expect("tree");

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(12.0, 2.0), &TerminalTextMeasurer);

    let scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("scene");
    let mut renderer = TerminalRenderer::new(12, 2);
    renderer.render(&scene);

    let first_line = renderer
        .to_plain_text()
        .lines()
        .next()
        .unwrap_or_default()
        .to_string();
    // "TOP" (top overlay, width 3) overwrites "MID" of "MID_OV" (middle overlay, width 8),
    // which overwrites "BASE_LAY" of "BASE_LAYER", leaving "ER" visible at columns 8..10.
    assert!(
        first_line.starts_with("TOP_OV  ER"),
        "expected stacked overlay text 'TOP_OV  ER', got {first_line:?}"
    );
}
