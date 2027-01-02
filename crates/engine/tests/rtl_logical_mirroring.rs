use std::sync::Arc;

use ironside_core::component::{BuildContext, Component, Key, WidgetNode};
use ironside_core::geometry::{LogicalInsets, Size};
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, LayoutDirection, LayoutMode,
    LogicalBorderSides, LogicalTextAlign, Position, Style,
};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{
    ArenaOutcome, ArenaParticipant, ArenaRecognizerKind, GestureArena, Runtime, ScreenEdge,
    ScrollAxisLock,
};

struct RtlLayoutFixture {
    direction: LayoutDirection,
}

impl Component for RtlLayoutFixture {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let icon = Arc::new(VectorGraphicData {
            title: "Back".to_string(),
            description: None,
            view_box: [0.0, 0.0, 24.0, 24.0],
            primitives: vec![VectorPrimitive::Line {
                x1: 4.0,
                y1: 12.0,
                x2: 20.0,
                y2: 12.0,
                stroke: Some(VectorColor::fixed(Color::white())),
                stroke_width: Some(2.0),
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("arrow".to_string()),
            }],
        });
        let directional_icon = WidgetNode::vector_graphic(Arc::clone(&icon))
            .with_style(Style::empty().size(24.0, 24.0).auto_flip_rtl(true));
        let non_directional_icon = WidgetNode::vector_graphic(icon)
            .with_style(Style::empty().size(24.0, 24.0).auto_flip_rtl(false));
        let inset_child =
            WidgetNode::container(vec![WidgetNode::text("Start")]).with_style(Style {
                position: Some(Position::Absolute),
                inset_logical: Some(LogicalInsets::new(Some(4.0), None, None, Some(10.0))),
                width: Some(40.0),
                height: Some(20.0),
                border_logical: Some(LogicalBorderSides {
                    start: Some(Border {
                        width: 4.0,
                        color: Color::rgb(255, 0, 0),
                        style: BorderStyle::Solid,
                    }),
                    ..LogicalBorderSides::default()
                }),
                text_align_logical: Some(LogicalTextAlign::Start),
                ..Style::default()
            });

        WidgetNode::container(vec![directional_icon, non_directional_icon, inset_child]).with_style(
            Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Start,
                    gap: 8.0,
                })),
                direction: Some(self.direction),
                padding_logical: Some(LogicalInsets::new(
                    Some(0.0),
                    Some(4.0),
                    Some(0.0),
                    Some(20.0),
                )),
                width: Some(200.0),
                height: Some(60.0),
                ..Style::default()
            },
        )
    }
}

#[test]
fn logical_insets_flex_row_and_directional_icon_mirror_across_ltr_and_rtl() {
    let measurer = MonospaceTextMeasurer::default();

    let mut ltr_rt = Runtime::new();
    ltr_rt.mount(RtlLayoutFixture {
        direction: LayoutDirection::Ltr,
    });
    let mut ltr_layout = LayoutTree::new();
    ltr_layout.sync_widget_tree(ltr_rt.widget_tree().unwrap());
    ltr_layout.compute(Constraints::tight(Size::new(200.0, 60.0)), &measurer);

    let mut rtl_rt = Runtime::new();
    rtl_rt.mount(RtlLayoutFixture {
        direction: LayoutDirection::Rtl,
    });
    let mut rtl_layout = LayoutTree::new();
    rtl_layout.sync_widget_tree(rtl_rt.widget_tree().unwrap());
    rtl_layout.compute(Constraints::tight(Size::new(200.0, 60.0)), &measurer);

    let ltr_root = ltr_rt.widget_tree().unwrap().root_id();
    let ltr_children = ltr_rt
        .widget_tree()
        .unwrap()
        .get(ltr_root)
        .unwrap()
        .children();
    let rtl_root = rtl_rt.widget_tree().unwrap().root_id();
    let rtl_children = rtl_rt
        .widget_tree()
        .unwrap()
        .get(rtl_root)
        .unwrap()
        .children();

    // First flex child starts at physical left padding_start=20 in LTR,
    // and at physical right (200 - padding_start(20) - width(24) = 156) in RTL.
    let ltr_first = ltr_layout.geometry(ltr_children[0]).unwrap().rect;
    let rtl_first = rtl_layout.geometry(rtl_children[0]).unwrap().rect;
    assert!((ltr_first.x - 20.0).abs() < 0.5);
    assert!((rtl_first.x - 156.0).abs() < 0.5);

    // Absolute child with inset_start=10 starts at x=10 in LTR, and right edge at 200-10=190 (x=150) in RTL.
    let ltr_abs = ltr_layout.geometry(ltr_children[2]).unwrap().rect;
    let rtl_abs = rtl_layout.geometry(rtl_children[2]).unwrap().rect;
    assert!((ltr_abs.x - 10.0).abs() < 0.5);
    assert!((rtl_abs.x - 150.0).abs() < 0.5);

    // Directional icon flips only in RTL; non-directional icon stays unflipped in both.
    let ltr_scene = SceneBuilder::build(ltr_rt.widget_tree().unwrap(), &ltr_layout);
    let rtl_scene = SceneBuilder::build(rtl_rt.widget_tree().unwrap(), &rtl_layout);
    assert!(
        (0..ltr_scene.draw_calls.len()).all(|i| !ltr_scene.auto_flip_rtl_for(i)),
        "LTR scene should not flip directional icons"
    );
    let flipped_count = (0..rtl_scene.draw_calls.len())
        .filter(|&i| rtl_scene.auto_flip_rtl_for(i))
        .count();
    assert_eq!(
        flipped_count, 1,
        "only directional icon with auto_flip_rtl=true should flip in RTL"
    );
}

struct FocusPair {
    direction: LayoutDirection,
}

impl Component for FocusPair {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let a = WidgetNode::component(FocusableLeaf("A"));
        let b = WidgetNode::component(FocusableLeaf("B"));
        WidgetNode::container(vec![a, b]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            direction: Some(self.direction),
            width: Some(200.0),
            height: Some(40.0),
            ..Style::default()
        })
    }
}

struct FocusableLeaf(&'static str);
impl Component for FocusableLeaf {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        WidgetNode::text(self.0).with_style(Style::empty().size(80.0, 32.0))
    }
}

#[test]
fn rtl_mirrors_arrow_focus_navigation_and_edge_back_swipe() {
    let measurer = MonospaceTextMeasurer::default();
    let mut rt = Runtime::new();
    rt.mount(FocusPair {
        direction: LayoutDirection::Rtl,
    });
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(200.0, 40.0)), &measurer);

    let root = rt.widget_tree().unwrap().root_id();
    let kids = rt
        .widget_tree()
        .unwrap()
        .get(root)
        .unwrap()
        .children()
        .to_vec();
    rt.set_focus(Some(kids[0])).unwrap();

    // In RTL, logical next (kids[0] -> kids[1]) is physically to the LEFT (ArrowLeft).
    assert_eq!(
        rt.focus_horizontal_with_layout(&layout, Key::ArrowLeft),
        Some(kids[1])
    );
    assert_eq!(rt.focused_widget(), Some(kids[1]));
    assert_eq!(
        rt.focus_horizontal_with_layout(&layout, Key::ArrowRight),
        Some(kids[0])
    );
    assert_eq!(rt.focused_widget(), Some(kids[0]));

    // Edge back swipe yields on the right edge swiping left in RTL.
    let participants = vec![
        ArenaParticipant {
            id: 1,
            kind: ArenaRecognizerKind::EdgeBackSwipe,
            axis_lock: ScrollAxisLock::Horizontal,
        },
        ArenaParticipant {
            id: 2,
            kind: ArenaRecognizerKind::HorizontalDrag,
            axis_lock: ScrollAxisLock::Horizontal,
        },
    ];
    let mut arena = GestureArena::default().with_layout_direction(LayoutDirection::Rtl);
    arena.on_pointer_down(1, (382.0, 200.0), 390.0, 0, &participants);
    let outcome = arena.on_pointer_move(1, (340.0, 200.0), 16);
    assert!(matches!(
        outcome,
        ArenaOutcome::EdgeSwipeYielded {
            edge: ScreenEdge::Right,
            ..
        }
    ));
}
