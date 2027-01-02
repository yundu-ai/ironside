use ironside_core::component::WidgetNode;
use ironside_engine::runtime::Runtime;
use ironside_reactivity::Signal;

use super::{
    BentoGrid, BentoItem, CardStack, Carousel, Form, FormRow, FormSection, LazyGrid, PagingAxis,
    PagingFeed, Sheet, SheetDetent, StickyHeaderList, StickySection, StretchyHeader,
    card_stack_transform, next_page_after_drag,
};

#[test]
fn sheet_detent_resolves_heights_and_clamps_fractions() {
    assert_eq!(SheetDetent::Medium.resolve_height(800.0), Some(400.0));
    assert_eq!(SheetDetent::Large.resolve_height(800.0), Some(720.0));
    assert_eq!(SheetDetent::Auto.resolve_height(800.0), None);
    assert_eq!(
        SheetDetent::Fraction(2.0).resolve_height(800.0),
        Some(800.0)
    );
    assert_eq!(
        SheetDetent::Fraction(0.01).resolve_height(800.0),
        Some(80.0)
    );
}

#[test]
fn stretchy_header_metrics_stretch_on_pull_and_collapse_on_scroll() {
    let (h0, s0) = StretchyHeader::compute_header_metrics(200.0, 120.0, 0.0);
    assert!((h0 - 200.0).abs() < 1e-3 && (s0 - 1.0).abs() < 1e-3);

    let (h_pull, s_pull) = StretchyHeader::compute_header_metrics(200.0, 120.0, -80.0);
    assert!((h_pull - 280.0).abs() < 1e-3 && s_pull > 1.3);

    let (h_scroll, _) = StretchyHeader::compute_header_metrics(200.0, 120.0, 100.0);
    assert!(h_scroll < 200.0);
}

#[test]
fn paging_feed_snap_math_respects_threshold_and_bounds() {
    assert_eq!(next_page_after_drag(0, 4, -20.0, 400.0, 0.25), 0);
    assert_eq!(next_page_after_drag(0, 4, -150.0, 400.0, 0.25), 1);
    assert_eq!(next_page_after_drag(3, 4, -200.0, 400.0, 0.25), 3);
    assert_eq!(next_page_after_drag(2, 4, 150.0, 400.0, 0.25), 1);
    assert_eq!(next_page_after_drag(0, 4, 200.0, 400.0, 0.25), 0);
}

#[test]
fn card_stack_transform_promotes_underlying_cards_during_drag() {
    let (y0, s0, o0) = card_stack_transform(0, 0.0);
    let (_y1_rest, s1_rest, _o1_rest) = card_stack_transform(1, 0.0);
    let (_y1_drag, s1_drag, _o1_drag) = card_stack_transform(1, 140.0);
    assert_eq!(y0, 0.0);
    assert_eq!(s0, 1.0);
    assert_eq!(o0, 1.0);
    assert!(s1_drag > s1_rest);
}

#[test]
fn sticky_header_list_tracks_active_section() {
    let scroll = Signal::new(0.0_f32);
    let list = StickyHeaderList::new(
        vec![
            StickySection::new(
                "a",
                WidgetNode::text("A"),
                32.0,
                vec![WidgetNode::text("1")],
            ),
            StickySection::new(
                "b",
                WidgetNode::text("B"),
                32.0,
                vec![WidgetNode::text("2")],
            ),
        ],
        scroll,
    );
    assert_eq!(list.active_sticky_section_index(0.0), None);
    assert_eq!(list.active_sticky_section_index(10.0), Some(0));
    assert_eq!(list.active_sticky_section_index(100.0), Some(1));
}

#[test]
fn all_new_mobile_layout_widgets_mount_cleanly() {
    let mut rt = Runtime::new();
    rt.mount(LazyGrid::new(
        2,
        vec![WidgetNode::text("a"), WidgetNode::text("b")],
    ));
    rt.mount(BentoGrid::new(
        3,
        vec![
            BentoItem::new(2, 1, WidgetNode::text("hero")),
            BentoItem::new(1, 1, WidgetNode::text("side")),
        ],
    ));
    rt.mount(Carousel::new(
        vec![WidgetNode::text("c1"), WidgetNode::text("c2")],
        Signal::new(0),
    ));
    rt.mount(
        PagingFeed::new(
            vec![WidgetNode::text("p1"), WidgetNode::text("p2")],
            Signal::new(0),
        )
        .axis(PagingAxis::Vertical),
    );
    rt.mount(CardStack::new(
        vec![WidgetNode::text("k1"), WidgetNode::text("k2")],
        Signal::new(0),
    ));
    rt.mount(
        Sheet::new(Signal::new(true))
            .title("Details")
            .detent(SheetDetent::Medium)
            .child(|_| WidgetNode::text("body")),
    );
    rt.mount(
        Form::new().section(
            FormSection::new()
                .header("Appearance")
                .row(FormRow::new("Theme", |_| WidgetNode::text("System"))),
        ),
    );
    rt.mount(StretchyHeader::new(
        WidgetNode::text("Cover"),
        200.0,
        vec![WidgetNode::text("Content")],
        Signal::new(0.0),
    ));
    rt.mount(StickyHeaderList::new(
        vec![StickySection::new(
            "s1",
            WidgetNode::text("Header"),
            32.0,
            vec![WidgetNode::text("Row")],
        )],
        Signal::new(0.0),
    ));
}

#[test]
fn pinned_header_keeps_viewport_separate_and_caps_header() {
    let host = super::pinned_header(
        WidgetNode::container(vec![]),
        WidgetNode::text("feed"),
        60.0,
    );
    let WidgetNode::Container { children, .. } = host else {
        panic!()
    };
    let [
        WidgetNode::Container {
            style: Some(style), ..
        },
        WidgetNode::Text { text, .. },
    ] = children.as_slice()
    else {
        panic!()
    };
    assert_eq!(text, "feed");
    assert_eq!(style.flex_shrink, Some(0.0));
    assert_eq!(style.max_height_percent, Some(60.0));
    assert_eq!(style.overflow_y, Some(ironside_core::style::Overflow::Auto));
}
