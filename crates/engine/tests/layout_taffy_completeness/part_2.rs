use super::*;

#[test]
fn flex_reverse_space_evenly_baseline_and_grid_minmax_autofit_autofill() {
    let measurer = measurer_10x20();

    // RowReverse
    let mut rev_row = LayoutTree::new();
    rev_row.upsert_leaf(id(2), Some(fixed_box(40.0, 20.0)), None);
    rev_row.upsert_leaf(id(3), Some(fixed_box(60.0, 20.0)), None);
    rev_row.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row_reverse())),
            ..fixed_box(200.0, 40.0)
        }),
        &[id(2), id(3)],
    );
    rev_row.set_root(Some(id(1)));
    rev_row.compute(Constraints::loose(), &measurer);
    assert_geom(
        &rev_row,
        id(2),
        (160.0, 0.0, 40.0, 20.0),
        "RowReverse first",
    );
    assert_geom(
        &rev_row,
        id(3),
        (100.0, 0.0, 60.0, 20.0),
        "RowReverse second",
    );

    // ColumnReverse
    let mut rev_col = LayoutTree::new();
    rev_col.upsert_leaf(id(2), Some(fixed_box(40.0, 20.0)), None);
    rev_col.upsert_leaf(id(3), Some(fixed_box(40.0, 30.0)), None);
    rev_col.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column_reverse())),
            ..fixed_box(100.0, 100.0)
        }),
        &[id(2), id(3)],
    );
    rev_col.set_root(Some(id(1)));
    rev_col.compute(Constraints::loose(), &measurer);
    assert_geom(
        &rev_col,
        id(2),
        (0.0, 80.0, 40.0, 20.0),
        "ColumnReverse first at bottom",
    );
    assert_geom(
        &rev_col,
        id(3),
        (0.0, 50.0, 40.0, 30.0),
        "ColumnReverse second above first",
    );

    // SpaceEvenly + Baseline
    let mut align_tree = LayoutTree::new();
    align_tree.upsert_leaf(id(2), Some(fixed_box(40.0, 60.0)), None);
    align_tree.upsert_leaf(id(3), Some(fixed_box(40.0, 20.0)), None);
    align_tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceEvenly,
                cross_align: FlexAlign::Baseline,
                gap: 0.0,
            })),
            ..fixed_box(200.0, 80.0)
        }),
        &[id(2), id(3)],
    );
    align_tree.set_root(Some(id(1)));
    align_tree.compute(Constraints::loose(), &measurer);
    // Remaining main space = 200 - 80 = 120, split into 3 equal gaps of 40px => x = 40, 120.
    // Baseline aligns bottom of 20px box with bottom of 60px box => y = 40.
    assert_geom(
        &align_tree,
        id(2),
        (40.0, 0.0, 40.0, 60.0),
        "SpaceEvenly + Baseline tall child",
    );
    assert_geom(
        &align_tree,
        id(3),
        (120.0, 40.0, 40.0, 20.0),
        "SpaceEvenly + Baseline short child aligned to baseline",
    );

    // Grid MinMax
    let mut minmax_tree = LayoutTree::new();
    minmax_tree.upsert_leaf(id(2), Some(Style::empty()), None);
    minmax_tree.upsert_leaf(id(3), Some(Style::empty()), None);
    minmax_tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![
                    GridTrack::MinMax {
                        min_px: 100.0,
                        max: GridTrackMax::Px(150.0),
                    },
                    GridTrack::MinMax {
                        min_px: 80.0,
                        max: GridTrackMax::Fr(1.0),
                    },
                ],
                rows: vec![GridTrack::Px(40.0)],
                column_gap: 0.0,
                row_gap: 0.0,
            })),
            ..fixed_box(400.0, 40.0)
        }),
        &[id(2), id(3)],
    );
    minmax_tree.set_root(Some(id(1)));
    minmax_tree.compute(Constraints::loose(), &measurer);
    assert_geom(
        &minmax_tree,
        id(2),
        (0.0, 0.0, 150.0, 40.0),
        "minmax(100px, 150px) expands to 150px",
    );
    assert_geom(
        &minmax_tree,
        id(3),
        (150.0, 0.0, 250.0, 40.0),
        "minmax(80px, 1fr) absorbs remaining 250px",
    );

    // Grid AutoFill vs AutoFit in 400px container with only 2 children (min_px = 100).
    let mut autofill = LayoutTree::new();
    autofill.upsert_leaf(id(2), Some(Style::empty()), None);
    autofill.upsert_leaf(id(3), Some(Style::empty()), None);
    autofill.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![GridTrack::AutoFill { min_px: 100.0 }],
                rows: vec![GridTrack::Px(40.0)],
                ..GridLayout::default()
            })),
            ..fixed_box(400.0, 40.0)
        }),
        &[id(2), id(3)],
    );
    autofill.set_root(Some(id(1)));
    autofill.compute(Constraints::loose(), &measurer);
    assert_geom(
        &autofill,
        id(2),
        (0.0, 0.0, 100.0, 40.0),
        "AutoFill preserves 4x100px tracks: item 0",
    );
    assert_geom(
        &autofill,
        id(3),
        (100.0, 0.0, 100.0, 40.0),
        "AutoFill preserves 4x100px tracks: item 1",
    );

    let mut autofit = LayoutTree::new();
    autofit.upsert_leaf(id(2), Some(Style::empty()), None);
    autofit.upsert_leaf(id(3), Some(Style::empty()), None);
    autofit.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![GridTrack::AutoFit { min_px: 100.0 }],
                rows: vec![GridTrack::Px(40.0)],
                ..GridLayout::default()
            })),
            ..fixed_box(400.0, 40.0)
        }),
        &[id(2), id(3)],
    );
    autofit.set_root(Some(id(1)));
    autofit.compute(Constraints::loose(), &measurer);
    assert_geom(
        &autofit,
        id(2),
        (0.0, 0.0, 200.0, 40.0),
        "AutoFit collapses empty tracks: item 0 expands to 200px",
    );
    assert_geom(
        &autofit,
        id(3),
        (200.0, 0.0, 200.0, 40.0),
        "AutoFit collapses empty tracks: item 1 expands to 200px",
    );
}

#[test]
fn rtl_layout_direction_mirrors_flex_grid_stack_and_inherits_from_locale() {
    let measurer = measurer_10x20();
    let arabic = LocaleId::new("ar-SA");
    let english = LocaleId::new("en-US");
    assert_eq!(LayoutDirection::from_locale(&arabic), LayoutDirection::Rtl);
    assert_eq!(LayoutDirection::from_locale(&english), LayoutDirection::Ltr);

    // 1. RTL Flex Row mirrors LTR child order and start-edge alignment.
    let mut row = LayoutTree::new();
    row.upsert_leaf(id(2), Some(fixed_box(60.0, 30.0)), None);
    row.upsert_leaf(id(3), Some(fixed_box(40.0, 30.0)), None);
    row.upsert_container(
        id(1),
        Some(Style {
            direction: Some(LayoutDirection::from_locale(&arabic)),
            width: Some(200.0),
            height: Some(30.0),
            ..flex_row(10.0)
        }),
        &[id(2), id(3)],
    );
    row.set_root(Some(id(1)));
    row.compute(Constraints::loose(), &measurer);
    // First child at right edge: x = 200 - 60 = 140; second child to its left with 10px gap: x = 90.
    assert_geom(&row, id(2), (140.0, 0.0, 60.0, 30.0), "RTL row first child");
    assert_geom(&row, id(3), (90.0, 0.0, 40.0, 30.0), "RTL row second child");

    // 2. RTL Grid mirrors columns right-to-left.
    let mut grid = LayoutTree::new();
    grid.upsert_leaf(id(2), Some(Style::empty()), None);
    grid.upsert_leaf(id(3), Some(Style::empty()), None);
    grid.upsert_container(
        id(1),
        Some(Style {
            direction: Some(LayoutDirection::Rtl),
            layout: Some(LayoutMode::Grid(GridLayout {
                columns: vec![GridTrack::Px(80.0), GridTrack::Px(120.0)],
                rows: vec![GridTrack::Px(40.0)],
                ..GridLayout::default()
            })),
            ..fixed_box(200.0, 40.0)
        }),
        &[id(2), id(3)],
    );
    grid.set_root(Some(id(1)));
    grid.compute(Constraints::loose(), &measurer);
    assert_geom(
        &grid,
        id(2),
        (120.0, 0.0, 80.0, 40.0),
        "RTL grid col 0 on right",
    );
    assert_geom(
        &grid,
        id(3),
        (0.0, 0.0, 120.0, 40.0),
        "RTL grid col 1 on left",
    );

    // 3. RTL Stack aligns TopStart to top-right corner.
    let mut stack = LayoutTree::new();
    stack.upsert_leaf(id(2), Some(fixed_box(50.0, 20.0)), None);
    stack.upsert_container(
        id(1),
        Some(Style {
            direction: Some(LayoutDirection::Rtl),
            width: Some(200.0),
            height: Some(80.0),
            ..stack_style(StackAlign::TopStart)
        }),
        &[id(2)],
    );
    stack.set_root(Some(id(1)));
    stack.compute(Constraints::loose(), &measurer);
    assert_geom(
        &stack,
        id(2),
        (150.0, 0.0, 50.0, 20.0),
        "RTL stack TopStart aligns to top-right",
    );

    // 4. Direction inheritance down nested containers + local LTR override + dynamic toggle.
    struct NestedDirectionApp {
        dir: ironside_reactivity::Signal<LayoutDirection>,
    }
    impl Component for NestedDirectionApp {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let inherited_row = WidgetNode::container(vec![
                WidgetNode::container(vec![]).with_style(fixed_box(40.0, 20.0)),
                WidgetNode::container(vec![]).with_style(fixed_box(30.0, 20.0)),
            ])
            .with_style(Style {
                width: Some(200.0),
                height: Some(20.0),
                ..flex_row(0.0)
            });

            let forced_ltr_row = WidgetNode::container(vec![
                WidgetNode::container(vec![]).with_style(fixed_box(40.0, 20.0)),
                WidgetNode::container(vec![]).with_style(fixed_box(30.0, 20.0)),
            ])
            .with_style(Style {
                direction: Some(LayoutDirection::Ltr),
                width: Some(200.0),
                height: Some(20.0),
                ..flex_row(0.0)
            });

            WidgetNode::container(vec![inherited_row, forced_ltr_row]).with_style(Style {
                direction: Some(self.dir.get()),
                width: Some(200.0),
                height: Some(40.0),
                ..flex_col(0.0)
            })
        }
    }

    let dir_sig = signal(LayoutDirection::Rtl);
    let mut rt = Runtime::new();
    let root = rt.mount(NestedDirectionApp { dir: dir_sig });
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 40.0), &measurer);

    let rows = rt.get_widget(root).unwrap().children().to_vec();
    let inherited_items = rt.get_widget(rows[0]).unwrap().children().to_vec();
    let forced_items = rt.get_widget(rows[1]).unwrap().children().to_vec();

    // Inherited row lays out right-to-left; forced LTR row stays left-to-right.
    assert_geom(
        &layout,
        inherited_items[0],
        (160.0, 0.0, 40.0, 20.0),
        "inherited RTL item 0",
    );
    assert_geom(
        &layout,
        inherited_items[1],
        (130.0, 0.0, 30.0, 20.0),
        "inherited RTL item 1",
    );
    assert_geom(
        &layout,
        forced_items[0],
        (0.0, 20.0, 40.0, 20.0),
        "forced LTR item 0",
    );
    assert_geom(
        &layout,
        forced_items[1],
        (40.0, 20.0, 30.0, 20.0),
        "forced LTR item 1",
    );

    // Dynamically switching root to LTR flips inherited row back to LTR.
    dir_sig.set(LayoutDirection::Ltr);
    rt.update();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 40.0), &measurer);
    assert_geom(
        &layout,
        inherited_items[0],
        (0.0, 0.0, 40.0, 20.0),
        "toggled back to LTR item 0",
    );
}
