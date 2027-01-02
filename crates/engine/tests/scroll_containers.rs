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
        DrawCall::Rectangle { color, .. } if *color == Color::rgba(120, 125, 135, 95)
    )));

    // Scrolling past bottom clamps at 140px; further scroll returns false (bubbles).
    assert!(rt.handle_wheel(&layout, children[2], ScrollDelta::Pixels(0.0, 500.0)));
    assert_eq!(rt.scroll_offset(root_id).y, 140.0);
    assert!(!rt.handle_wheel(&layout, children[2], ScrollDelta::Pixels(0.0, 20.0)));

    // scroll_into_view brings offscreen item 0 back to top (offset.y = 0.0).
    assert!(rt.scroll_into_view(&layout, children[0]));
    assert_eq!(rt.scroll_offset(root_id).y, 0.0);
}

struct DynamicScrollList {
    count: ironside_reactivity::Signal<usize>,
}

impl Component for DynamicScrollList {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let n = self.count.get();
        let items: Vec<WidgetNode> = (0..n)
            .map(|i| {
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(180.0),
                    height: Some(40.0),
                    flex_shrink: Some(0.0),
                    background_color: Some(Color::rgb(40 + (i as u8) * 30, 90, 140)),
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
fn shrinking_scroll_content_clamps_offset_and_never_culls_visible_items() {
    let count = ironside_reactivity::Signal::new(6usize);
    let mut rt = Runtime::new();
    let root_id = rt.mount(DynamicScrollList { count });

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::default());

    let first_child = rt.get_widget(root_id).unwrap().children()[0];
    assert!(rt.handle_wheel(&layout, first_child, ScrollDelta::Pixels(0.0, 140.0)));
    assert_eq!(rt.scroll_offset(root_id).y, 140.0);

    // Shrink content from 6 items (240px) down to 1 item (40px < 100px viewport -> max_scroll = 0).
    count.set(1);
    rt.update();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::default());

    // Defense in depth: even before `clamp_scroll_offsets`, SceneBuilder clamps the rendered
    // scroll translation so item 0 is visible at y = 0 instead of being culled off-screen.
    let scene_before_clamp = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    assert!(scene_before_clamp.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { rect, color, .. }
            if *color == Color::rgb(40, 90, 140) && (rect.y - 0.0).abs() < 1e-4
    )));

    // `clamp_scroll_offsets` resets the stored offset back to 0 and is idempotent on repeat calls.
    assert!(rt.clamp_scroll_offsets(&layout));
    assert_eq!(rt.scroll_offset(root_id).y, 0.0);
    assert!(!rt.clamp_scroll_offsets(&layout));
}

struct KeyedTabView<const TAB: usize> {
    items: usize,
    key: &'static str,
}

impl<const TAB: usize> Component for KeyedTabView<TAB> {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let children: Vec<WidgetNode> = (0..self.items)
            .map(|i| {
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(180.0),
                    height: Some(40.0),
                    flex_shrink: Some(0.0),
                    background_color: Some(Color::rgb(30 + (i as u8) * 20, 80, 120)),
                    ..Style::default()
                })
            })
            .collect();
        WidgetNode::container(children)
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(200.0),
                height: Some(100.0),
                overflow_y: Some(Overflow::Auto),
                ..Style::default()
            })
            .with_semantic_key(ironside_core::semantic::SemanticKey::new(self.key).unwrap())
    }
}

struct TabSwitcher {
    tab: ironside_reactivity::Signal<usize>,
}

impl Component for TabSwitcher {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let active = match self.tab.get() {
            0 => WidgetNode::component(KeyedTabView::<0> {
                items: 6,
                key: "demo/tab/recipes/scroll",
            }),
            _ => WidgetNode::component(KeyedTabView::<1> {
                items: 1,
                key: "demo/tab/inbox/scroll",
            }),
        };
        WidgetNode::container(vec![active]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(100.0),
            ..Style::default()
        })
    }
}

#[test]
fn semantic_keyed_scroll_containers_preserve_offset_across_tab_switches() {
    let tab = ironside_reactivity::Signal::new(0usize);
    let mut rt = Runtime::new();
    let root_id = rt.mount(TabSwitcher { tab });

    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &measurer);

    let tab0_scroll_id = rt.get_widget(root_id).unwrap().children()[0];
    let tab0_first_item = rt.get_widget(tab0_scroll_id).unwrap().children()[0];
    assert!(rt.handle_wheel(&layout, tab0_first_item, ScrollDelta::Pixels(0.0, 120.0)));
    assert_eq!(rt.scroll_offset(tab0_scroll_id).y, 120.0);

    // Switch to shorter Tab 1: independent scroll position starts at 0.
    tab.set(1);
    rt.update();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &measurer);
    rt.clamp_scroll_offsets(&layout);
    let tab1_scroll_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_ne!(tab1_scroll_id, tab0_scroll_id);
    assert_eq!(rt.scroll_offset(tab1_scroll_id).y, 0.0);

    // Switch back to Tab 0: previous scroll offset (120px) is restored automatically.
    tab.set(0);
    rt.update();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &measurer);
    rt.clamp_scroll_offsets(&layout);
    let tab0_restored_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(rt.scroll_offset(tab0_restored_id).y, 120.0);

    // Scroll Tab 0 back to top (0px), switch away and back -> must stay at 0px.
    rt.set_scroll_offset(
        tab0_restored_id,
        ironside_engine::runtime::ScrollOffset::default(),
    );
    tab.set(1);
    rt.update();
    tab.set(0);
    rt.update();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &measurer);
    let tab0_reset_id = rt.get_widget(root_id).unwrap().children()[0];
    assert_eq!(rt.scroll_offset(tab0_reset_id).y, 0.0);
}
