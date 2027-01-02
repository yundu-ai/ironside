use super::*;

#[test]
fn border_and_border_sides_reserve_taffy_box_model_space() {
    let measurer = measurer_10x20();

    // Uniform border + padding inside a fixed 200x100 container.
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(
        id(2),
        Some(Style {
            flex_grow: Some(1.0),
            height: Some(30.0),
            ..Style::empty()
        }),
        None,
    );
    tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(200.0),
            height: Some(100.0),
            padding: Some(Insets::all(10.0)),
            border: Some(solid_border(6.0)),
            ..flex_row(0.0)
        }),
        &[id(2)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(&tree, id(1), (0.0, 0.0, 200.0, 100.0), "bordered container");
    // Child inset by border(6) + padding(10) = 16; inner width = 200 - 12 - 20 = 168.
    assert_geom(
        &tree,
        id(2),
        (16.0, 16.0, 168.0, 30.0),
        "child inset inside uniform border",
    );

    // Asymmetric per-side borders on an auto-sized container.
    let mut sides_tree = LayoutTree::new();
    sides_tree.upsert_leaf(id(2), Some(fixed_box(50.0, 20.0)), None);
    sides_tree.upsert_container(
        id(1),
        Some(Style {
            border_sides: Some(BorderSides {
                top: Some(solid_border(4.0)),
                right: Some(solid_border(8.0)),
                bottom: Some(solid_border(12.0)),
                left: Some(solid_border(16.0)),
            }),
            ..flex_col(0.0)
        }),
        &[id(2)],
    );
    sides_tree.set_root(Some(id(1)));
    sides_tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &sides_tree,
        id(1),
        (0.0, 0.0, 74.0, 36.0),
        "auto container includes asymmetric border widths",
    );
    assert_geom(
        &sides_tree,
        id(2),
        (16.0, 4.0, 50.0, 20.0),
        "child offset by left=16 top=4 borders",
    );
}

#[test]
fn independent_overflow_axes_and_scroll_auto_clip_subtree_bounds_and_hit_test() {
    let mut rt = Runtime::new();
    let root = rt.mount(IndependentOverflowApp);
    let tree = rt.widget_tree().expect("mounted tree");

    let children = tree.get(root).unwrap().children();
    let clip_x_box = children[0];
    let clip_x_child = tree.get(clip_x_box).unwrap().children()[0];
    let scroll_box = children[1];
    let scroll_item_0 = tree.get(scroll_box).unwrap().children()[0];
    let scroll_item_1 = tree.get(scroll_box).unwrap().children()[1];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Size::new(300.0, 200.0), &MonospaceTextMeasurer::default());

    // Box A is at (0, 0, 80, 50) with child (0, 0, 160, 120):
    // X overflow at (100, 25) is clipped -> hits root.
    assert_eq!(layout.hit_test(tree, Point::new(100.0, 25.0)), Some(root));
    // Y overflow at (40, 90) remains visible -> hits child!
    assert_eq!(
        layout.hit_test(tree, Point::new(40.0, 90.0)),
        Some(clip_x_child)
    );
    // Corner outside both X clip and Y bounds is clipped -> hits root.
    assert_eq!(layout.hit_test(tree, Point::new(100.0, 90.0)), Some(root));

    // Box B (Overflow::Auto) is at (120, 0, 80, 50); scroll_item_1 lies at y=50..100.
    // Outside viewport at (150, 75) MUST be clipped by SubtreeBounds & hit test -> hits root.
    assert_eq!(layout.hit_test(tree, Point::new(150.0, 75.0)), Some(root));
    // Inside viewport at scroll_y = 0 hits scroll_item_0.
    assert_eq!(
        layout.hit_test_with_scroll(tree, Point::new(150.0, 25.0), |_| (0.0, 0.0)),
        Some(scroll_item_0)
    );
    // Scrolling down 50px brings scroll_item_1 into (150, 25), while (150, 75) stays clipped.
    assert_eq!(
        layout.hit_test_with_scroll(tree, Point::new(150.0, 25.0), |w| {
            if w == scroll_box {
                (0.0, 50.0)
            } else {
                (0.0, 0.0)
            }
        }),
        Some(scroll_item_1)
    );
    assert_eq!(
        layout.hit_test_with_scroll(tree, Point::new(150.0, 75.0), |w| {
            if w == scroll_box {
                (0.0, 50.0)
            } else {
                (0.0, 0.0)
            }
        }),
        Some(root)
    );
}

#[test]
fn margin_auto_centering_and_percentage_spacing_constraints() {
    let measurer = measurer_10x20();

    // 1. Horizontal + vertical margin: auto centering inside 300x200 flex column.
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(100.0),
            height: Some(40.0),
            margin_auto: Some(MarginAuto::all()),
            ..Style::empty()
        }),
        None,
    );
    tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(300.0),
            height: Some(200.0),
            ..flex_col(0.0)
        }),
        &[id(2)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);
    assert_geom(
        &tree,
        id(2),
        (100.0, 80.0, 100.0, 40.0),
        "margin: auto centers both axes",
    );

    // 2. Mixed pixel vertical margin + horizontal margin: auto.
    let mut mixed_tree = LayoutTree::new();
    mixed_tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(100.0),
            height: Some(40.0),
            margin: Some(Insets::vertical(12.0)),
            margin_auto: Some(MarginAuto::horizontal()),
            ..Style::empty()
        }),
        None,
    );
    mixed_tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(300.0),
            height: Some(200.0),
            ..flex_col(0.0)
        }),
        &[id(2)],
    );
    mixed_tree.set_root(Some(id(1)));
    mixed_tree.compute(Constraints::loose(), &measurer);
    assert_geom(
        &mixed_tree,
        id(2),
        (100.0, 12.0, 100.0, 40.0),
        "margin: 12px auto centers horizontally with 12px top margin",
    );

    // 3. Percentage padding, margin, min_width, max_width:
    // CSS resolves percentage padding against the parent's width (400px), so place the padded
    // container inside a 400px root: 5% horizontal padding = 20px each side => inner width = 360px.
    let mut pct_tree = LayoutTree::new();
    pct_tree.upsert_leaf(
        id(3),
        Some(Style {
            min_width_percent: Some(50.0),
            height: Some(20.0),
            margin_percent: Some(Insets::new(0.0, 0.0, 0.0, 10.0)),
            ..Style::empty()
        }),
        None,
    );
    pct_tree.upsert_leaf(
        id(4),
        Some(Style {
            width: Some(300.0),
            max_width_percent: Some(25.0),
            height: Some(20.0),
            ..Style::empty()
        }),
        None,
    );
    pct_tree.upsert_container(
        id(2),
        Some(Style {
            width: Some(400.0),
            height: Some(200.0),
            padding_percent: Some(Insets::horizontal(5.0)),
            ..flex_col(0.0)
        }),
        &[id(3), id(4)],
    );
    pct_tree.upsert_container(id(1), Some(fixed_box(400.0, 200.0)), &[id(2)]);
    pct_tree.set_root(Some(id(1)));
    pct_tree.compute(Constraints::loose(), &measurer);

    // Padded box inner width = 400 - 20 - 20 = 360.
    // Child 3: left padding 20 + 10% of 360 (=36) => x=56; min_width 50% of 360 => w=180.
    assert_geom(
        &pct_tree,
        id(3),
        (56.0, 0.0, 180.0, 20.0),
        "percent padding/margin/min_width",
    );
    // Child 4: capped by max_width 25% of 360 = 90.
    assert_geom(
        &pct_tree,
        id(4),
        (20.0, 20.0, 90.0, 20.0),
        "percent max_width caps explicit width",
    );
}
