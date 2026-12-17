use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::scene::{Clip, Color, DrawCall};
use ironside_core::style::{Border, BorderStyle, Style};
use ironside_engine::layout::{
    FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree, MonospaceTextMeasurer, Overflow,
    SceneBuilder,
};
use ironside_engine::runtime::{
    Event, EventPropagation, PointerButton, PointerEvent, Runtime, WidgetChanges,
};
use ironside_reactivity::{Signal, signal};

struct PreorderPage;

impl Component for PreorderPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::text("Title"),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(24.0),
                    height: Some(16.0),
                    background_color: Some(Color::rgb(200, 100, 50)),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    gap: 6.0,
                    ..FlexLayout::row()
                })),
                padding: Some(Insets::all(4.0)),
                background_color: Some(Color::rgb(40, 50, 60)),
                ..Style::empty()
            }),
            WidgetNode::text("Footer"),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(10.0)),
            background_color: Some(Color::rgb(10, 20, 30)),
            ..Style::empty()
        })
    }
}

#[test]
fn preorder_painting_emits_parent_before_children_in_declaration_order() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(PreorderPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let root_children = tree.get(root_id).unwrap().children();
    let (card_id, footer_id) = (root_children[0], root_children[1]);
    let card_children = tree.get(card_id).unwrap().children();
    let (title_id, badge_id) = (card_children[0], card_children[1]);

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let scene = SceneBuilder::build(tree, &layout);

    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: layout.geometry(root_id).unwrap().rect,
                color: Color::rgb(10, 20, 30),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Rectangle {
                rect: layout.geometry(card_id).unwrap().rect,
                color: Color::rgb(40, 50, 60),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Text {
                position: layout.geometry(title_id).unwrap().position(),
                text: "Title".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
            DrawCall::Rectangle {
                rect: layout.geometry(badge_id).unwrap().rect,
                color: Color::rgb(200, 100, 50),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Text {
                position: layout.geometry(footer_id).unwrap().position(),
                text: "Footer".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
        ]
    );
}

struct PureStructuralTree;

impl Component for PureStructuralTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::empty(),
            WidgetNode::placeholder("unstyled-slot").with_style(Style {
                width: Some(40.0),
                height: Some(20.0),
                ..Style::empty()
            }),
            WidgetNode::text(""),
            WidgetNode::container(vec![WidgetNode::empty()]).with_style(Style {
                padding: Some(Insets::all(8.0)),
                width: Some(100.0),
                height: Some(50.0),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            padding: Some(Insets::all(12.0)),
            ..Style::empty()
        })
    }
}

struct StructuralWithSingleVisibleText;

impl Component for StructuralWithSingleVisibleText {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::empty(),
            WidgetNode::container(vec![WidgetNode::text("OnlyVisible")]).with_style(Style {
                padding: Some(Insets::all(6.0)),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            ..Style::empty()
        })
    }
}

#[test]
fn structural_containers_empty_and_unstyled_placeholders_emit_zero_draw_calls() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut rt = Runtime::new();
    let _root = rt.mount(PureStructuralTree);
    let tree = rt.widget_tree().expect("mounted tree");

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(200.0, 120.0), &measurer);

    let scene = SceneBuilder::build(tree, &layout);
    assert!(scene.draw_calls.is_empty());

    let root_id = rt.mount(StructuralWithSingleVisibleText);
    let tree = rt.widget_tree().expect("mounted tree");
    let inner_container_id = tree.get(root_id).unwrap().children()[1];
    let text_id = tree.get(inner_container_id).unwrap().children()[0];

    layout.sync_widget_tree(tree);
    assert!(SceneBuilder::build(tree, &layout).draw_calls.is_empty());

    layout.compute(Size::new(200.0, 120.0), &measurer);
    let scene = SceneBuilder::build(tree, &layout);
    assert_eq!(
        scene.draw_calls,
        vec![DrawCall::Text {
            position: layout.geometry(text_id).unwrap().position(),
            text: "OnlyVisible".to_string(),
            color: Color::black(),
            font_size: 14.0,
        }]
    );
}

struct VisualAttributesShowcase;

impl Component for VisualAttributesShowcase {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let solid_border = Border {
            width: 2.0,
            color: Color::rgb(255, 128, 0),
            style: BorderStyle::Solid,
        };
        let dashed_border = Border {
            width: 1.5,
            color: Color::rgb(0, 120, 215),
            style: BorderStyle::Dashed,
        };
        let dotted_border = Border {
            width: 1.0,
            color: Color::rgb(120, 120, 120),
            style: BorderStyle::Dotted,
        };

        WidgetNode::container(vec![
            WidgetNode::container(vec![]).with_style(Style {
                width: Some(80.0),
                height: Some(30.0),
                border: Some(dashed_border),
                corner_radius: Some(6.0),
                ..Style::empty()
            }),
            WidgetNode::text("Styled").with_style(Style {
                background_color: Some(Color::rgb(240, 245, 255)),
                border: Some(dotted_border),
                corner_radius: Some(4.0),
                color: Some(Color::rgb(20, 40, 160)),
                font_size: Some(18.0),
                ..Style::empty()
            }),
            WidgetNode::text("DefaultSize").with_style(Style {
                color: Some(Color::rgb(10, 150, 30)),
                ..Style::empty()
            }),
            WidgetNode::text("DefaultColor").with_style(Style {
                font_size: Some(22.0),
                ..Style::empty()
            }),
            WidgetNode::placeholder("avatar").with_style(Style {
                width: Some(32.0),
                height: Some(32.0),
                background_color: Some(Color::rgb(180, 190, 200)),
                corner_radius: Some(16.0),
                ..Style::empty()
            }),
            WidgetNode::text("").with_style(Style {
                width: Some(20.0),
                height: Some(10.0),
                background_color: Some(Color::rgb(90, 90, 90)),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 4.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(8.0)),
            background_color: Some(Color::white()),
            border: Some(solid_border),
            corner_radius: Some(12.0),
            ..Style::empty()
        })
    }
}

#[test]
fn visual_attributes_passthrough_covers_border_corner_radius_text_styles_and_placeholders() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(VisualAttributesShowcase);
    let tree = rt.widget_tree().expect("mounted tree");

    let children = tree.get(root_id).unwrap().children();
    let (
        border_only_id,
        styled_text_id,
        default_size_id,
        default_color_id,
        placeholder_id,
        empty_bg_text_id,
    ) = (
        children[0],
        children[1],
        children[2],
        children[3],
        children[4],
        children[5],
    );

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(300.0, 300.0), &measurer);

    let scene = SceneBuilder::build(tree, &layout);

    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: layout.geometry(root_id).unwrap().rect,
                color: Color::white(),
                corner_radius: 12.0,
                border: Some(Border {
                    width: 2.0,
                    color: Color::rgb(255, 128, 0),
                    style: BorderStyle::Solid,
                }),
            },
            DrawCall::Rectangle {
                rect: layout.geometry(border_only_id).unwrap().rect,
                color: Color::transparent(),
                corner_radius: 6.0,
                border: Some(Border {
                    width: 1.5,
                    color: Color::rgb(0, 120, 215),
                    style: BorderStyle::Dashed,
                }),
            },
            DrawCall::Rectangle {
                rect: layout.geometry(styled_text_id).unwrap().rect,
                color: Color::rgb(240, 245, 255),
                corner_radius: 4.0,
                border: Some(Border {
                    width: 1.0,
                    color: Color::rgb(120, 120, 120),
                    style: BorderStyle::Dotted,
                }),
            },
            DrawCall::Text {
                position: layout.geometry(styled_text_id).unwrap().position(),
                text: "Styled".to_string(),
                color: Color::rgb(20, 40, 160),
                font_size: 18.0,
            },
            DrawCall::Text {
                position: layout.geometry(default_size_id).unwrap().position(),
                text: "DefaultSize".to_string(),
                color: Color::rgb(10, 150, 30),
                font_size: 14.0,
            },
            DrawCall::Text {
                position: layout.geometry(default_color_id).unwrap().position(),
                text: "DefaultColor".to_string(),
                color: Color::black(),
                font_size: 22.0,
            },
            DrawCall::Rectangle {
                rect: layout.geometry(placeholder_id).unwrap().rect,
                color: Color::rgb(180, 190, 200),
                corner_radius: 16.0,
                border: None,
            },
            DrawCall::Rectangle {
                rect: layout.geometry(empty_bg_text_id).unwrap().rect,
                color: Color::rgb(90, 90, 90),
                corner_radius: 0.0,
                border: None,
            },
        ]
    );
}

struct StyledInnerChip;

impl Component for StyledInnerChip {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text("Chip").with_style(Style {
            color: Some(Color::white()),
            font_size: Some(16.0),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::all(6.0)),
            corner_radius: Some(8.0),
            ..Style::empty()
        })
    }
}

struct MidTransparentWrapper;

impl Component for MidTransparentWrapper {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(StyledInnerChip)
    }
}

struct OuterWrapperHost;

impl Component for OuterWrapperHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(MidTransparentWrapper).with_style(Style {
                background_color: Some(Color::rgb(30, 110, 220)),
                border: Some(Border {
                    width: 1.0,
                    color: Color::rgb(15, 60, 140),
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            padding: Some(Insets::all(10.0)),
            ..Style::empty()
        })
    }
}

#[test]
fn transparent_component_wrapper_forwards_styles_and_emits_inner_draw_calls() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(OuterWrapperHost);
    let tree = rt.widget_tree().expect("mounted tree");

    let wrapper_id = tree.get(root_id).unwrap().children()[0];
    let inner_chip_id = tree.get(wrapper_id).unwrap().children()[0];
    let chip_text_id = tree.get(inner_chip_id).unwrap().children()[0];

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(200.0, 100.0), &measurer);

    let scene = SceneBuilder::build(tree, &layout);

    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: layout.geometry(inner_chip_id).unwrap().rect,
                color: Color::rgb(30, 110, 220),
                corner_radius: 8.0,
                border: Some(Border {
                    width: 1.0,
                    color: Color::rgb(15, 60, 140),
                    style: BorderStyle::Solid,
                }),
            },
            DrawCall::Text {
                position: layout.geometry(chip_text_id).unwrap().position(),
                text: "Chip".to_string(),
                color: Color::white(),
                font_size: 16.0,
            },
        ]
    );
}

struct NestedClipPage;

impl Component for NestedClipPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::container(vec![WidgetNode::text("InsideNested")]).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout::column())),
                    width: Some(100.0),
                    height: Some(60.0),
                    padding: Some(Insets::all(4.0)),
                    background_color: Some(Color::rgb(220, 230, 240)),
                    corner_radius: Some(4.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
                WidgetNode::text("InsideOuter"),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 6.0,
                    ..FlexLayout::column()
                })),
                width: Some(200.0),
                height: Some(120.0),
                padding: Some(Insets::all(8.0)),
                background_color: Some(Color::rgb(245, 245, 245)),
                corner_radius: Some(10.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            WidgetNode::text("Outside"),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::column()
            })),
            ..Style::empty()
        })
    }
}

#[test]
fn overflow_clip_emits_self_rect_before_clip_and_nests_clip_pairs_properly() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(NestedClipPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let root_children = tree.get(root_id).unwrap().children();
    let (outer_clip_id, outside_text_id) = (root_children[0], root_children[1]);
    let outer_children = tree.get(outer_clip_id).unwrap().children();
    let (inner_clip_id, inside_outer_id) = (outer_children[0], outer_children[1]);
    let inside_nested_id = tree.get(inner_clip_id).unwrap().children()[0];

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(300.0, 240.0), &measurer);

    let outer_rect = layout.geometry(outer_clip_id).unwrap().rect;
    let inner_rect = layout.geometry(inner_clip_id).unwrap().rect;

    let scene = SceneBuilder::build(tree, &layout);

    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: outer_rect,
                color: Color::rgb(245, 245, 245),
                corner_radius: 10.0,
                border: None,
            },
            DrawCall::PushClip(Clip {
                rect: outer_rect,
                corner_radius: 10.0,
            }),
            DrawCall::Rectangle {
                rect: inner_rect,
                color: Color::rgb(220, 230, 240),
                corner_radius: 4.0,
                border: None,
            },
            DrawCall::PushClip(Clip {
                rect: inner_rect,
                corner_radius: 4.0,
            }),
            DrawCall::Text {
                position: layout.geometry(inside_nested_id).unwrap().position(),
                text: "InsideNested".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
            DrawCall::PopClip,
            DrawCall::Text {
                position: layout.geometry(inside_outer_id).unwrap().position(),
                text: "InsideOuter".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
            DrawCall::PopClip,
            DrawCall::Text {
                position: layout.geometry(outside_text_id).unwrap().position(),
                text: "Outside".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
        ]
    );
}

struct EmptyClipContainers;

impl Component for EmptyClipContainers {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![
                WidgetNode::empty(),
                WidgetNode::text(""),
                WidgetNode::container(vec![WidgetNode::empty()]).with_style(Style {
                    width: Some(40.0),
                    height: Some(20.0),
                    overflow: Some(Overflow::Clip),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                width: Some(100.0),
                height: Some(50.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            WidgetNode::container(vec![
                WidgetNode::empty(),
                WidgetNode::container(vec![]).with_style(Style {
                    width: Some(20.0),
                    height: Some(20.0),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                width: Some(100.0),
                height: Some(50.0),
                background_color: Some(Color::rgb(200, 210, 220)),
                corner_radius: Some(6.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            ..Style::empty()
        })
    }
}

#[test]
fn overflow_clip_without_visual_children_omits_redundant_empty_clip_pair() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(EmptyClipContainers);
    let tree = rt.widget_tree().expect("mounted tree");

    let styled_empty_clip_id = tree.get(root_id).unwrap().children()[1];

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(200.0, 200.0), &measurer);

    let scene = SceneBuilder::build(tree, &layout);

    assert_eq!(
        scene.draw_calls,
        vec![DrawCall::Rectangle {
            rect: layout.geometry(styled_empty_clip_id).unwrap().rect,
            color: Color::rgb(200, 210, 220),
            corner_radius: 6.0,
            border: None,
        }]
    );
}

#[derive(Clone)]
struct BannerState {
    label: String,
    height: f32,
    bg: Color,
    text_color: Color,
    font_size: f32,
    clip: bool,
}

struct ReactiveBannerPage {
    state: Signal<BannerState>,
}

impl Component for ReactiveBannerPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let s = self.state.get();
        WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::text(s.label).with_style(Style {
                color: Some(s.text_color),
                font_size: Some(s.font_size),
                ..Style::empty()
            })])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                width: Some(180.0),
                height: Some(s.height),
                padding: Some(Insets::all(6.0)),
                background_color: Some(s.bg),
                corner_radius: Some(8.0),
                overflow: Some(if s.clip {
                    Overflow::Clip
                } else {
                    Overflow::Visible
                }),
                ..Style::empty()
            }),
            WidgetNode::text("Footer"),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 10.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(10.0)),
            ..Style::empty()
        })
    }
}

#[test]
fn reactive_signal_update_refreshes_layout_and_render_scene() {
    let state = signal(BannerState {
        label: "Idle".to_string(),
        height: 40.0,
        bg: Color::rgb(20, 40, 60),
        text_color: Color::white(),
        font_size: 14.0,
        clip: false,
    });

    let mut rt = Runtime::new();
    rt.mount(ReactiveBannerPage {
        state: state.clone(),
    });

    let last_changes: Rc<RefCell<Option<WidgetChanges>>> = Rc::new(RefCell::new(None));
    let cb_changes = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *cb_changes.borrow_mut() = Some(changes.clone());
    });

    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    let tree = rt.widget_tree().expect("mounted tree");
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(300.0, 240.0), &measurer);

    let initial_scene = SceneBuilder::build(tree, &layout);
    assert_eq!(
        initial_scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: Rect::new(10.0, 10.0, 180.0, 40.0),
                color: Color::rgb(20, 40, 60),
                corner_radius: 8.0,
                border: None,
            },
            DrawCall::Text {
                position: Point::new(16.0, 16.0),
                text: "Idle".to_string(),
                color: Color::white(),
                font_size: 14.0,
            },
            DrawCall::Text {
                position: Point::new(10.0, 60.0),
                text: "Footer".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
        ]
    );

    state.set(BannerState {
        label: "Active".to_string(),
        height: 80.0,
        bg: Color::rgb(180, 30, 50),
        text_color: Color::rgb(255, 240, 120),
        font_size: 20.0,
        clip: true,
    });
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("widget changes");
    assert!(!changes.is_empty());

    let updated_tree = rt.widget_tree().expect("updated tree");
    layout.sync_changes(updated_tree, &changes);
    layout.compute(Size::new(300.0, 240.0), &measurer);

    let updated_scene = SceneBuilder::build(updated_tree, &layout);
    let updated_banner_rect = Rect::new(10.0, 10.0, 180.0, 80.0);
    assert_eq!(
        updated_scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: updated_banner_rect,
                color: Color::rgb(180, 30, 50),
                corner_radius: 8.0,
                border: None,
            },
            DrawCall::PushClip(Clip {
                rect: updated_banner_rect,
                corner_radius: 8.0,
            }),
            DrawCall::Text {
                position: Point::new(16.0, 16.0),
                text: "Active".to_string(),
                color: Color::rgb(255, 240, 120),
                font_size: 20.0,
            },
            DrawCall::PopClip,
            DrawCall::Text {
                position: Point::new(10.0, 100.0),
                text: "Footer".to_string(),
                color: Color::black(),
                font_size: 14.0,
            },
        ]
    );
}

struct PaddedAndInvisibleStylesPage;

impl Component for PaddedAndInvisibleStylesPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                width: Some(40.0),
                height: Some(20.0),
                background_color: Some(Color::transparent()),
                border: Some(Border {
                    width: 0.0,
                    color: Color::rgb(255, 0, 0),
                    style: BorderStyle::Solid,
                }),
                ..Style::empty()
            })])
            .with_style(Style {
                width: Some(100.0),
                height: Some(40.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
            WidgetNode::text("Padded").with_style(Style {
                padding: Some(Insets {
                    top: 6.0,
                    right: 12.0,
                    bottom: 6.0,
                    left: 10.0,
                }),
                background_color: Some(Color::rgb(40, 80, 120)),
                color: Some(Color::white()),
                font_size: Some(-5.0),
                corner_radius: Some(-2.0),
                ..Style::empty()
            }),
        ])
    }
}

#[test]
fn padded_text_offsets_draw_position_and_invisible_styles_emit_no_redundant_draw_calls() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(PaddedAndInvisibleStylesPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let text_id = tree.get(root_id).unwrap().children()[1];
    let text_rect = layout.geometry(text_id).unwrap().rect;

    let scene = SceneBuilder::build(tree, &layout);
    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: text_rect,
                color: Color::rgb(40, 80, 120),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Text {
                position: Point::new(text_rect.x + 10.0, text_rect.y + 6.0),
                text: "Padded".to_string(),
                color: Color::white(),
                font_size: 14.0,
            },
        ]
    );
}

struct ClickableCounterPage {
    clicks: Signal<usize>,
}

impl Component for ClickableCounterPage {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let clicks = self.clicks.clone();
        ctx.on_event(move |event| {
            if matches!(event, Event::Pointer(_)) {
                clicks.set(clicks.get() + 1);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let count = self.clicks.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("Clicks:{count}")).with_style(Style {
                color: Some(Color::white()),
                font_size: Some(16.0),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            width: Some(120.0),
            height: Some(40.0),
            padding: Some(Insets::all(8.0)),
            background_color: Some(if count == 0 {
                Color::rgb(60, 60, 60)
            } else {
                Color::rgb(30, 140, 70)
            }),
            ..Style::empty()
        })
    }
}

#[test]
fn hit_test_event_dispatch_updates_layout_and_rebuilt_render_scene() {
    let clicks = signal(0usize);
    let mut rt = Runtime::new();
    let latest_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let changes_sink = Rc::clone(&latest_changes);
    let _sub = rt.subscribe_changes(move |c| {
        *changes_sink.borrow_mut() = c.clone();
    });

    rt.mount(ClickableCounterPage {
        clicks: clicks.clone(),
    });
    let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &measurer);

    let target_id = layout
        .hit_test(rt.widget_tree().unwrap(), Point::new(20.0, 16.0))
        .expect("should hit button");
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        target_id,
        (20.0, 16.0),
        PointerButton::Left,
    )))
    .expect("dispatch succeeds");

    rt.update();
    let changes = latest_changes.borrow().clone();
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    layout.compute(Size::new(200.0, 100.0), &measurer);

    let scene = SceneBuilder::build(rt.widget_tree().unwrap(), &layout);
    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: Rect::new(0.0, 0.0, 200.0, 100.0),
                color: Color::rgb(30, 140, 70),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Text {
                position: Point::new(8.0, 8.0),
                text: "Clicks:1".to_string(),
                color: Color::white(),
                font_size: 16.0,
            },
        ]
    );
}

#[test]
fn scene_builder_emits_image_and_vector_graphic_draw_calls_with_hit_test() {
    use std::sync::Arc;

    use ironside_core::scene::ImageId;
    use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};

    struct MediaLeavesPage {
        graphic: Arc<VectorGraphicData>,
    }

    impl Component for MediaLeavesPage {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::image_with_alt(ImageId::new(7), "Video Frame").with_style(Style {
                    width: Some(120.0),
                    height: Some(60.0),
                    background_color: Some(Color::rgb(10, 20, 30)),
                    ..Style::empty()
                }),
                WidgetNode::vector_graphic(Arc::clone(&self.graphic)).with_style(Style {
                    width: Some(80.0),
                    height: Some(40.0),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                ..Style::empty()
            })
        }
    }

    let graphic = Arc::new(VectorGraphicData {
        title: "Badge".into(),
        description: None,
        view_box: [0.0, 0.0, 80.0, 40.0],
        primitives: vec![VectorPrimitive::Rect {
            x: 4.0,
            y: 4.0,
            width: 72.0,
            height: 32.0,
            rx: None,
            ry: None,
            fill: Some(Color::rgb(255, 100, 0).into()),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: Some("bg".into()),
        }],
    });

    let mut rt = Runtime::new();
    let root_id = rt.mount(MediaLeavesPage {
        graphic: Arc::clone(&graphic),
    });
    let tree = rt.widget_tree().expect("mounted tree");
    let children = tree.get(root_id).unwrap().children();
    let (img_id, vg_id) = (children[0], children[1]);

    let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(200.0, 150.0), &measurer);

    assert_eq!(layout.hit_test(tree, Point::new(10.0, 10.0)), Some(img_id));
    assert_eq!(layout.hit_test(tree, Point::new(10.0, 70.0)), Some(vg_id));

    let scene = SceneBuilder::build(tree, &layout);
    assert_eq!(
        scene.draw_calls,
        vec![
            DrawCall::Rectangle {
                rect: Rect::new(0.0, 0.0, 120.0, 60.0),
                color: Color::rgb(10, 20, 30),
                corner_radius: 0.0,
                border: None,
            },
            DrawCall::Image {
                rect: Rect::new(0.0, 0.0, 120.0, 60.0),
                image_id: ImageId::new(7),
            },
            DrawCall::VectorGraphic {
                rect: Rect::new(0.0, 60.0, 80.0, 40.0),
                data: graphic,
                current_color: Color::black(),
            },
        ]
    );
}
