use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Rect, Size};
use ironside_core::style::{FlexLayout, LayoutMode, Position, Style};
use ironside_engine::layout::{
    LayoutTree, MonospaceTextMeasurer, Placement, PlacementAlign, PlacementSide, place,
};
use ironside_engine::runtime::Runtime;

struct AbsoluteDemo;

impl Component for AbsoluteDemo {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(80.0),
                height: Some(30.0),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                position: Some(Position::Absolute),
                inset: Some(Insets::new(Some(10.0), None, None, Some(25.0))),
                width: Some(40.0),
                height: Some(20.0),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                position: Some(Position::Absolute),
                inset: Some(Insets::new(None, Some(15.0), Some(12.0), None)),
                width: Some(50.0),
                height: Some(24.0),
                ..Style::default()
            }),
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(80.0),
                height: Some(30.0),
                ..Style::default()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(200.0),
            height: Some(150.0),
            ..Style::default()
        })
    }
}

#[test]
fn absolute_position_and_inset_map_to_taffy_without_shifting_flow_siblings() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(AbsoluteDemo);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 150.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root_id).unwrap().children();
    let flow_first = layout.geometry(children[0]).unwrap().rect;
    let abs_top_left = layout.geometry(children[1]).unwrap().rect;
    let abs_bottom_right = layout.geometry(children[2]).unwrap().rect;
    let flow_second = layout.geometry(children[3]).unwrap().rect;

    assert_eq!(flow_first, Rect::new(0.0, 0.0, 80.0, 30.0));
    assert_eq!(flow_second, Rect::new(0.0, 30.0, 80.0, 30.0));
    assert_eq!(abs_top_left, Rect::new(25.0, 10.0, 40.0, 20.0));
    assert_eq!(abs_bottom_right, Rect::new(135.0, 114.0, 50.0, 24.0));
}

#[test]
fn place_handles_all_four_sides_and_alignments_in_open_viewport() {
    let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
    let anchor = Rect::new(300.0, 250.0, 100.0, 40.0);
    let content = Size::new(120.0, 60.0);

    let bottom_start = place(
        anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Bottom, PlacementAlign::Start).with_offset(4.0),
    );
    assert_eq!(bottom_start, Rect::new(300.0, 294.0, 120.0, 60.0));

    let top_center = place(
        anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Top, PlacementAlign::Center).with_offset(6.0),
    );
    assert_eq!(top_center, Rect::new(290.0, 184.0, 120.0, 60.0));

    let left_end = place(
        anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Left, PlacementAlign::End).with_offset(8.0),
    );
    assert_eq!(left_end, Rect::new(172.0, 230.0, 120.0, 60.0));

    let right_start = place(
        anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Right, PlacementAlign::Start).with_offset(5.0),
    );
    assert_eq!(right_start, Rect::new(405.0, 250.0, 120.0, 60.0));
}

#[test]
fn place_flips_and_shifts_at_all_four_corners_and_shrinks_oversized_content() {
    let viewport = Rect::new(0.0, 0.0, 400.0, 300.0);
    let content = Size::new(140.0, 80.0);

    // Bottom-right corner: Bottom flips to Top, Start shifts left into viewport.
    let br_anchor = Rect::new(340.0, 260.0, 50.0, 30.0);
    let br = place(
        br_anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Bottom, PlacementAlign::Start),
    );
    assert_eq!(br, Rect::new(260.0, 180.0, 140.0, 80.0));

    // Top-left corner: Top flips to Bottom, End shifts right into viewport.
    let tl_anchor = Rect::new(10.0, 10.0, 50.0, 30.0);
    let tl = place(
        tl_anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Top, PlacementAlign::End),
    );
    assert_eq!(tl, Rect::new(0.0, 40.0, 140.0, 80.0));

    // Top-right corner: Right flips to Left, Center shifts down into viewport.
    let tr_anchor = Rect::new(350.0, 5.0, 40.0, 20.0);
    let tr = place(
        tr_anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Right, PlacementAlign::Center),
    );
    assert_eq!(tr, Rect::new(210.0, 0.0, 140.0, 80.0));

    // Bottom-left corner: Left flips to Right, Center shifts up into viewport.
    let bl_anchor = Rect::new(5.0, 275.0, 40.0, 20.0);
    let bl = place(
        bl_anchor,
        content,
        viewport,
        Placement::new(PlacementSide::Left, PlacementAlign::Center),
    );
    assert_eq!(bl, Rect::new(45.0, 220.0, 140.0, 80.0));

    // Oversized content shrinks to fit viewport.
    let huge = place(
        Rect::new(100.0, 100.0, 20.0, 20.0),
        Size::new(600.0, 500.0),
        viewport,
        Placement::default(),
    );
    assert_eq!(huge, Rect::new(0.0, 0.0, 400.0, 300.0));
}
