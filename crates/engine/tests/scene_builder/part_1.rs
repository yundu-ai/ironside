use super::*;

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
