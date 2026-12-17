use ironside_core::component::{BuildContext, Component, ScrollDelta, WidgetNode};
use ironside_core::geometry::{Point, Size};
use ironside_core::scene::DrawCall;
use ironside_core::style::{Color, FlexLayout, LayoutMode, Overflow, Style};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;

struct ScrollListDemo;

impl Component for ScrollListDemo {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let items: Vec<WidgetNode> = (0..6)
            .map(|i| {
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(180.0),
                    height: Some(40.0),
                    flex_shrink: Some(0.0),
                    background_color: Some(Color::rgb(20 + i * 30, 60, 120)),
                    ..Style::default()
                })
            })
            .collect();

        WidgetNode::container(items).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(100.0),
            overflow: Some(Overflow::Auto),
            ..Style::default()
        })
    }
}

#[test]
fn scroll_container_consumes_wheel_shifts_hit_test_clips_scene_and_scrolls_into_view() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(ScrollListDemo);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    // 6 items * 40px = 240px content in 100px viewport -> max_scroll_y = 140px.

    // Before scroll: y=10 hits item 0.
    let hit0 =
        layout.hit_test_with_scroll(rt.widget_tree().unwrap(), Point::new(10.0, 10.0), |id| {
            let o = rt.scroll_offset(id);
            (o.x, o.y)
        });
    assert_eq!(hit0, Some(children[0]));

    // Scroll down by 80px -> offset.y = 80.0, y=10 now hits item 2 (y=80..120).
    assert!(rt.handle_wheel(&layout, children[0], ScrollDelta::Pixels(0.0, 80.0)));
    assert_eq!(rt.scroll_offset(root_id).y, 80.0);

    let hit2 =
        layout.hit_test_with_scroll(rt.widget_tree().unwrap(), Point::new(10.0, 10.0), |id| {
            let o = rt.scroll_offset(id);
            (o.x, o.y)
        });
    assert_eq!(hit2, Some(children[2]));

    // SceneBuilder clips to viewport, translates children by -80px, and draws scrollbar thumb.
    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    assert!(
        scene
            .draw_calls
            .iter()
            .any(|dc| matches!(dc, DrawCall::PushClip(_)))
    );
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { rect, color, .. }
            if *color == Color::rgb(80, 60, 120) && (rect.y - 0.0).abs() < 1e-4
    )));
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { color, .. } if *color == Color::rgba(160, 170, 185, 160)
    )));

    // Scrolling past bottom clamps at 140px; further scroll returns false (bubbles).
    assert!(rt.handle_wheel(&layout, children[2], ScrollDelta::Pixels(0.0, 500.0)));
    assert_eq!(rt.scroll_offset(root_id).y, 140.0);
    assert!(!rt.handle_wheel(&layout, children[2], ScrollDelta::Pixels(0.0, 20.0)));

    // scroll_into_view brings offscreen item 0 back to top (offset.y = 0.0).
    assert!(rt.scroll_into_view(&layout, children[0]));
    assert_eq!(rt.scroll_offset(root_id).y, 0.0);
}
