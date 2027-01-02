use super::*;

#[test]
fn hit_test_inverts_2d_translate_scale_rotate_and_preserves_subtree_bounds() {
    let mut rt = Runtime::new();
    let root = rt.mount(TransformHitTestApp);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root).unwrap().children();
    let (translated, scaled, rotated_90, rotated_45, singular) = (
        children[0],
        children[1],
        children[2],
        children[3],
        children[4],
    );

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(400.0, 400.0), &MonospaceTextMeasurer::default());

    // Translated: layout at (0, 0, 40, 40), moved to (150, 50, 40, 40).
    assert_eq!(
        layout.hit_test(tree, Point::new(170.0, 70.0)),
        Some(translated)
    );
    // Original untransformed spot now hits root instead of translated.
    assert_eq!(layout.hit_test(tree, Point::new(20.0, 20.0)), Some(root));

    // Scaled 2x around (80, 110) => covers x in [40, 120), y in [90, 130).
    assert_eq!(layout.hit_test(tree, Point::new(45.0, 95.0)), Some(scaled));
    assert_eq!(
        layout.hit_test(tree, Point::new(115.0, 125.0)),
        Some(scaled)
    );
    assert_eq!(layout.hit_test(tree, Point::new(35.0, 110.0)), Some(root));

    // Rotated 90° around (100, 170) => horizontal 80x20 bar becomes vertical 20x80 covering x:[90,110), y:[130,210).
    assert_eq!(
        layout.hit_test(tree, Point::new(100.0, 135.0)),
        Some(rotated_90)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(100.0, 205.0)),
        Some(rotated_90)
    );
    // Former left/right arms at (65, 170) and (135, 170) are now empty!
    assert_eq!(layout.hit_test(tree, Point::new(65.0, 170.0)), Some(root));
    assert_eq!(layout.hit_test(tree, Point::new(135.0, 170.0)), Some(root));

    // Rotated 45° around center (250, 250) of 100x100 square.
    // Top tip of rotated diamond is at y = 250 - 70.71 = 179.29 -> (250, 185) is OUTSIDE original [200,300] but INSIDE rotated diamond!
    assert_eq!(
        layout.hit_test(tree, Point::new(250.0, 185.0)),
        Some(rotated_45)
    );
    // Original top-left corner (205, 205) is OUTSIDE rotated diamond (|dx|+|dy| = 90 > 50*sqrt(2) ~= 70.71)!
    assert_eq!(layout.hit_test(tree, Point::new(205.0, 205.0)), Some(root));

    // Singular zero-scale box cannot be hit even at its layout origin.
    let s_rect = layout.geometry(singular).unwrap().rect;
    assert_ne!(
        layout.hit_test(tree, Point::new(s_rect.x + 10.0, s_rect.y + 10.0)),
        Some(singular)
    );
}

#[test]
fn ancestor_clip_constrains_transformed_descendant_hit_test() {
    let mut rt = Runtime::new();
    let root = rt.mount(ClippedTranslatedApp);
    let tree = rt.widget_tree().expect("tree");

    let clip_box = tree.get(root).unwrap().children()[0];
    let moved_child = tree.get(clip_box).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::default());

    // Inside both clip [0,100) and translated child [70,130) -> hits moved_child.
    assert_eq!(
        layout.hit_test(tree, Point::new(85.0, 30.0)),
        Some(moved_child)
    );
    // Inside translated child [70,130) but outside ancestor clip [0,100) -> clipped, hits root!
    assert_eq!(layout.hit_test(tree, Point::new(115.0, 30.0)), Some(root));
    // Inside clip [0,100) but left of translated child -> hits clip_box.
    assert_eq!(
        layout.hit_test(tree, Point::new(30.0, 30.0)),
        Some(clip_box)
    );
}

#[test]
fn hit_test_composes_nested_parent_and_child_2d_transforms() {
    let mut rt = Runtime::new();
    let root = rt.mount(NestedTransformsApp);
    let tree = rt.widget_tree().expect("tree");

    let parent = tree.get(root).unwrap().children()[0];
    let child = tree.get(parent).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(300.0, 300.0), &MonospaceTextMeasurer::default());

    // Screen (130, 75) -> parent local (50, 25) -> child rotated local (25, 50) -> inside child!
    assert_eq!(layout.hit_test(tree, Point::new(130.0, 75.0)), Some(child));
    // Screen (105, 100) -> parent local (25, 50) -> rotated child does NOT cover x=25 -> hits parent!
    assert_eq!(
        layout.hit_test(tree, Point::new(105.0, 100.0)),
        Some(parent)
    );
    // Screen (20, 20) -> outside translated parent -> hits root!
    assert_eq!(layout.hit_test(tree, Point::new(20.0, 20.0)), Some(root));
}

#[test]
fn rtl_column_mirrors_cross_axis_start_and_end_and_incremental_transform_sync_updates_bounds() {
    let measurer = measurer_10x20();

    // RTL Column with cross_align: Start packs children against the right edge.
    let mut col = LayoutTree::new();
    col.upsert_leaf(id(2), Some(fixed_box(60.0, 20.0)), None);
    col.upsert_leaf(
        id(3),
        Some(Style {
            align_self: Some(FlexAlign::End),
            ..fixed_box(40.0, 20.0)
        }),
        None,
    );
    col.upsert_container(
        id(1),
        Some(Style {
            direction: Some(LayoutDirection::Rtl),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Start,
                gap: 0.0,
            })),
            ..fixed_box(200.0, 80.0)
        }),
        &[id(2), id(3)],
    );
    col.set_root(Some(id(1)));
    col.compute(Constraints::loose(), &measurer);
    assert_geom(
        &col,
        id(2),
        (140.0, 0.0, 60.0, 20.0),
        "RTL column cross_align Start aligns right",
    );
    assert_geom(
        &col,
        id(3),
        (0.0, 20.0, 40.0, 20.0),
        "RTL column align_self End aligns left",
    );

    // Incremental update of border + transform refreshes both geometry and hit-test SubtreeBounds.
    struct DynamicBoxApp {
        shifted: ironside_reactivity::Signal<bool>,
    }
    impl Component for DynamicBoxApp {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let shifted = self.shifted.get();
            WidgetNode::container(vec![WidgetNode::container(vec![]).with_style(Style {
                transform: shifted.then_some(Transform::translate(100.0, 0.0)),
                ..fixed_box(40.0, 40.0)
            })])
            .with_style(Style {
                border: shifted.then(|| solid_border(5.0)),
                ..fixed_box(200.0, 100.0)
            })
        }
    }

    let shifted = signal(false);
    let mut rt = Runtime::new();
    let root = rt.mount(DynamicBoxApp { shifted });
    let child = rt.get_widget(root).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &measurer);
    assert_geom(&layout, child, (0.0, 0.0, 40.0, 40.0), "initial child");
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(20.0, 20.0)),
        Some(child)
    );

    let last_changes = std::rc::Rc::new(std::cell::RefCell::new(None));
    let sink = std::rc::Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |c| *sink.borrow_mut() = Some(c.clone()));

    shifted.set(true);
    rt.update();
    let changes = last_changes
        .borrow_mut()
        .take()
        .expect("incremental changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    layout.compute(Size::new(200.0, 100.0), &measurer);

    // Border 5px shifts layout origin to (5, 5); translate(+100, 0) moves visual hit box to (105..145, 5..45).
    assert_geom(&layout, child, (5.0, 5.0, 40.0, 40.0), "bordered child");
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(125.0, 25.0)),
        Some(child)
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(20.0, 20.0)),
        Some(root)
    );
}
