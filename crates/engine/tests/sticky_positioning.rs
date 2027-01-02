//! End-to-end tests for native `Position::Sticky` layout, `SceneBuilder` clamping, and
//! scroll-aware `HitTest` alignment.

use std::collections::HashMap;

use ironside_core::geometry::{Insets, Point, Size};
use ironside_core::scene::DrawCall;
use ironside_core::style::{
    Color, FlexLayout, LayoutMode, Overflow, Position, Style, WidgetInteractionState,
};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder};

#[test]
fn native_sticky_header_pins_in_scene_and_matches_hit_test() {
    let scroll_id = WidgetId::new(1);
    let lead_id = WidgetId::new(2);
    let section_id = WidgetId::new(3);
    let sticky_id = WidgetId::new(4);
    let body_id = WidgetId::new(5);
    let tail_id = WidgetId::new(6);
    let sticky_color = Color::rgb(255, 64, 32);

    let mut nodes = HashMap::new();
    nodes.insert(
        scroll_id,
        Widget::new(
            scroll_id,
            None,
            WidgetKind::Container,
            vec![lead_id, section_id, tail_id],
        )
        .with_style(Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(300.0),
            height: Some(200.0),
            overflow_y: Some(Overflow::Scroll),
            ..Style::empty()
        })),
    );
    nodes.insert(
        lead_id,
        Widget::new(lead_id, Some(scroll_id), WidgetKind::Container, vec![]).with_style(Some(
            Style {
                width: Some(300.0),
                height: Some(100.0),
                flex_shrink: Some(0.0),
                ..Style::empty()
            },
        )),
    );
    nodes.insert(
        section_id,
        Widget::new(
            section_id,
            Some(scroll_id),
            WidgetKind::Container,
            vec![sticky_id, body_id],
        )
        .with_style(Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(300.0),
            height: Some(200.0),
            flex_shrink: Some(0.0),
            ..Style::empty()
        })),
    );
    nodes.insert(
        sticky_id,
        Widget::new(sticky_id, Some(section_id), WidgetKind::Container, vec![]).with_style(Some(
            Style {
                width: Some(300.0),
                height: Some(40.0),
                flex_shrink: Some(0.0),
                position: Some(Position::Sticky),
                inset: Some(Insets::new(Some(0.0), None, None, None)),
                background_color: Some(sticky_color),
                ..Style::empty()
            },
        )),
    );
    nodes.insert(
        body_id,
        Widget::new(body_id, Some(section_id), WidgetKind::Container, vec![]).with_style(Some(
            Style {
                width: Some(300.0),
                height: Some(160.0),
                flex_shrink: Some(0.0),
                ..Style::empty()
            },
        )),
    );
    nodes.insert(
        tail_id,
        Widget::new(tail_id, Some(scroll_id), WidgetKind::Container, vec![]).with_style(Some(
            Style {
                width: Some(300.0),
                height: Some(300.0),
                flex_shrink: Some(0.0),
                ..Style::empty()
            },
        )),
    );

    let tree = WidgetTree::new(scroll_id, nodes);
    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    layout.sync_widget_tree(&tree);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let find_sticky_rect = |scroll_y: f32| {
        let scene = SceneBuilder::build_with_state_and_scroll(
            &tree,
            &layout,
            |_| WidgetInteractionState::default(),
            |id| {
                if id == scroll_id {
                    (0.0, scroll_y)
                } else {
                    (0.0, 0.0)
                }
            },
        );
        scene
            .draw_calls
            .iter()
            .find_map(|dc| match dc {
                DrawCall::Rectangle { rect, color, .. } if *color == sticky_color => Some(*rect),
                _ => None,
            })
            .expect("sticky rect present")
    };

    // Scroll y=180: section top=100, bottom=300 => header pins at viewport y=0.
    let pinned = find_sticky_rect(180.0);
    assert!(
        (pinned.y - 0.0).abs() < 0.01,
        "expected y=0, got {}",
        pinned.y
    );
    let hit = layout.hit_test_with_scroll(&tree, Point::new(50.0, 20.0), |id| {
        if id == scroll_id {
            (0.0, 180.0)
        } else {
            (0.0, 0.0)
        }
    });
    assert_eq!(hit, Some(sticky_id));

    // Scroll y=280: section bottom=300, header height=40 => pushed up to y=-20.
    let pushed = find_sticky_rect(280.0);
    assert!(
        (pushed.y - (-20.0)).abs() < 0.01,
        "expected y=-20, got {}",
        pushed.y
    );
}
