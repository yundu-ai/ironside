use ironside_core::component::{
    BuildContext, Component, PointerButton, PointerEvent, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::style::{CursorShape, FlexLayout, LayoutMode, Style, TextOverflow};
use ironside_engine::layout::{
    LayoutTree, MonospaceTextMeasurer, SceneBuilder, truncate_with_ellipsis,
};
use ironside_engine::runtime::Runtime;

struct EllipsisAndCursorDemo;

impl Component for EllipsisAndCursorDemo {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("very-long-download-filename-archive.tar.gz").with_style(Style {
                width: Some(80.0),
                height: Some(24.0),
                font_size: Some(14.0),
                text_overflow: Some(TextOverflow::Ellipsis),
                cursor: Some(CursorShape::Pointer),
                ..Style::default()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(60.0),
            cursor: Some(CursorShape::Text),
            ..Style::default()
        })
    }
}

#[test]
fn truncate_with_ellipsis_respects_max_width_and_letter_spacing() {
    let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);
    assert_eq!(
        truncate_with_ellipsis("hello", 100.0, 14.0, 0.0, &measurer),
        "hello"
    );
    // 5 chars * 8px = 40px fits "hell…"; 4 chars = 32px -> "hel…"
    assert_eq!(
        truncate_with_ellipsis("hello world", 32.0, 14.0, 0.0, &measurer),
        "hel…"
    );
    // With letter_spacing = 2px: 3 chars -> 24 + 4 = 28 <= 32, 4 chars -> 32 + 6 = 38 > 32 -> "he…"
    assert_eq!(
        truncate_with_ellipsis("hello world", 32.0, 14.0, 2.0, &measurer),
        "he…"
    );
}

#[test]
fn scene_builder_applies_ellipsis_and_runtime_resolves_hovered_cursor() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(EllipsisAndCursorDemo);
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 60.0), &MonospaceTextMeasurer::default());

    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    let rendered = scene.draw_calls.iter().find_map(|dc| match dc {
        DrawCall::Text { text, .. } => Some(text.as_str()),
        _ => None,
    });
    assert!(rendered.is_some_and(|t| t.ends_with('…') && t.len() < 42));

    assert_eq!(rt.hovered_cursor(), CursorShape::Default);
    rt.dispatch_pointer(
        Some(child_id),
        PointerEvent {
            kind: PointerEventKind::Move,
            ..PointerEvent::down(child_id, (10.0, 10.0), PointerButton::Left)
        },
    )
    .unwrap();
    assert_eq!(rt.hovered_cursor(), CursorShape::Pointer);

    rt.dispatch_pointer(
        Some(root_id),
        PointerEvent {
            kind: PointerEventKind::Move,
            ..PointerEvent::down(root_id, (150.0, 40.0), PointerButton::Left)
        },
    )
    .unwrap();
    assert_eq!(rt.hovered_cursor(), CursorShape::Text);
}
