use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Overflow, Style};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;

struct LongScrollList(usize);

impl Component for LongScrollList {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let items: Vec<WidgetNode> = (0..self.0)
            .map(|i| {
                WidgetNode::container(vec![WidgetNode::text(format!("Row {i}"))]).with_style(
                    Style {
                        height: Some(20.0),
                        background_color: Some(Color::rgb(30, 40, 50)),
                        ..Style::default()
                    },
                )
            })
            .collect();
        WidgetNode::container(items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                ..FlexLayout::default()
            })),
            width: Some(200.0),
            height: Some(100.0),
            overflow: Some(Overflow::Scroll),
            ..Style::default()
        })
    }
}

#[test]
fn scene_builder_culls_offscreen_children_inside_scroll_container() {
    let mut rt = Runtime::new();
    let _root = rt.mount(LongScrollList(200));
    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(200.0, 100.0)), &measurer);

    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    let text_calls: Vec<&str> = scene
        .draw_calls
        .iter()
        .filter_map(|c| match c {
            DrawCall::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();

    // Viewport is 100px tall with 20px rows -> only ~5 visible rows should be emitted out of 200!
    assert!(
        text_calls.len() <= 8,
        "expected viewport culling to emit <= 8 rows, got {}",
        text_calls.len()
    );
    assert!(text_calls.contains(&"Row 0"));
    assert!(!text_calls.contains(&"Row 150"));
}
