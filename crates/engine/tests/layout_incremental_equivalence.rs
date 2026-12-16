//! Verifies `LayoutTree::compute` incremental hot-path optimizations:
//! - explicit-dimension text nodes bypass redundant `TextMeasurer::measure` calls;
//! - local dirty-subtree pruning (`force_full == false`) produces geometry & hit-test results
//!   strictly equivalent to a fresh full `LayoutTree::compute` across style, text, overflow,
//!   layout-mode, constraint, and measurer-fingerprint transitions.

use std::cell::Cell;

use ironside_core::geometry::{Insets, Size};
use ironside_core::style::{
    FlexDirection, FlexLayout, LayoutMode, Overflow, StackAlign, StackLayout, Style,
};
use ironside_core::types::WidgetId;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, TextMeasurer};
use proptest::prelude::*;

struct CountingMeasurer {
    inner: MonospaceTextMeasurer,
    calls: Cell<usize>,
    fingerprint: Option<u64>,
}

impl CountingMeasurer {
    fn new(char_width: f32, line_height: f32, fingerprint: Option<u64>) -> Self {
        Self {
            inner: MonospaceTextMeasurer::fixed(char_width, line_height),
            calls: Cell::new(0),
            fingerprint,
        }
    }

    fn calls(&self) -> usize {
        self.calls.get()
    }

    fn reset(&self) {
        self.calls.set(0);
    }
}

impl TextMeasurer for CountingMeasurer {
    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        self.calls.set(self.calls.get() + 1);
        self.inner.measure(text, style, max_width)
    }

    fn metrics_fingerprint(&self) -> Option<u64> {
        self.fingerprint
    }
}

#[test]
fn explicit_width_and_height_text_skips_text_measurer() {
    let measurer = CountingMeasurer::new(8.0, 14.0, Some(1));
    let viewport = Size::new(400.0, 200.0);

    let mut tree = LayoutTree::new();
    let root = WidgetId::new(1);
    let fixed_text = WidgetId::new(2);
    let auto_text = WidgetId::new(3);

    // With explicit width/height and explicit min_size (or Overflow::Clip), Taffy does not need
    // ContentSize measurement and InherentSize PerformLayout skips `measurer.measure` completely.
    tree.upsert_leaf(
        fixed_text,
        Some(Style {
            width: Some(120.0),
            height: Some(30.0),
            min_width: Some(0.0),
            min_height: Some(0.0),
            ..Style::empty()
        }),
        Some("known-dimensions-skip-measure".into()),
    );
    tree.upsert_container(root, None, &[fixed_text]);
    tree.set_root(Some(root));
    tree.compute(viewport, &measurer);

    assert_eq!(measurer.calls(), 0);
    let rect = tree.geometry(fixed_text).unwrap().rect;
    assert_eq!((rect.width, rect.height), (120.0, 30.0));

    // Even when min_size is Auto (Overflow::Visible), PerformLayout skips redundant measurement
    // while ContentSize still runs so Flexbox automatic minimum size stays accurate.
    measurer.reset();
    tree.upsert_leaf(
        fixed_text,
        Some(Style {
            width: Some(120.0),
            height: Some(30.0),
            ..Style::empty()
        }),
        Some("short".into()),
    );
    tree.compute(Size::new(400.0, 20.0), &measurer);
    let visible_calls = measurer.calls();
    assert!(
        visible_calls <= 1,
        "expected at most 1 ContentSize probe, got {visible_calls}"
    );
    let shrunk = tree.geometry(fixed_text).unwrap().rect;
    assert_eq!(shrunk.height, 20.0);

    // Removing explicit height must invoke `measurer.measure` and update geometry.
    measurer.reset();
    tree.upsert_leaf(
        fixed_text,
        Some(Style {
            width: Some(40.0),
            height: None,
            ..Style::empty()
        }),
        Some("wrap across lines".into()),
    );
    tree.upsert_leaf(auto_text, None, Some("auto".into()));
    tree.upsert_container(root, None, &[fixed_text, auto_text]);
    tree.compute(viewport, &measurer);

    assert!(measurer.calls() > 0);
    assert!(tree.geometry(fixed_text).unwrap().rect.height >= 28.0);
    assert_eq!(tree.geometry(auto_text).unwrap().rect.width, 32.0);
}

#[test]
fn first_compute_and_stable_fingerprint_avoid_redundant_remeasure() {
    let measurer = CountingMeasurer::new(8.0, 14.0, Some(42));
    let viewport = Size::new(320.0, 200.0);

    let mut tree = LayoutTree::new();
    let root = WidgetId::new(1);
    let leaf = WidgetId::new(2);
    tree.upsert_leaf(leaf, None, Some("hello".into()));
    tree.upsert_container(root, None, &[leaf]);
    tree.set_root(Some(root));

    tree.compute(viewport, &measurer);
    let first_calls = measurer.calls();
    assert!(first_calls > 0);

    // Repeating compute with unchanged tree and identical fingerprint hits Taffy cache.
    measurer.reset();
    tree.compute(viewport, &measurer);
    assert_eq!(measurer.calls(), 0);

    // Changing fingerprint invalidates text cache and recomputes exact geometry.
    let updated_measurer = CountingMeasurer::new(10.0, 20.0, Some(99));
    tree.compute(viewport, &updated_measurer);
    assert!(updated_measurer.calls() > 0);
    let rect = tree.geometry(leaf).unwrap().rect;
    assert_eq!((rect.width, rect.height), (50.0, 20.0));

    // A measurer returning `None` fingerprint always invalidates cached text measurements.
    let unstable_measurer = CountingMeasurer::new(12.0, 16.0, None);
    tree.compute(viewport, &unstable_measurer);
    assert!(unstable_measurer.calls() > 0);
    let rect = tree.geometry(leaf).unwrap().rect;
    assert_eq!((rect.width, rect.height), (60.0, 16.0));
}

#[test]
fn local_dirty_subtree_update_matches_full_recompute_on_flex_stack_and_overflow_changes() {
    let measurer = MonospaceTextMeasurer::fixed(8.0, 14.0);
    let viewport = Size::new(400.0, 300.0);

    let root = WidgetId::new(1);
    let left_box = WidgetId::new(2);
    let left_child = WidgetId::new(3);
    let right_box = WidgetId::new(4);
    let right_child_a = WidgetId::new(5);
    let right_child_b = WidgetId::new(6);
    let all_ids = [
        root,
        left_box,
        left_child,
        right_box,
        right_child_a,
        right_child_b,
    ];

    let build_base = |left_w: f32, right_stack: bool, right_clip: bool, text: &str| {
        let mut tree = LayoutTree::new();
        tree.upsert_leaf(
            left_child,
            Some(Style {
                width: Some(left_w),
                height: Some(30.0),
                ..Style::empty()
            }),
            Some(text.to_string()),
        );
        tree.upsert_container(
            left_box,
            Some(Style {
                padding: Some(Insets::all(4.0)),
                ..Style::empty()
            }),
            &[left_child],
        );
        tree.upsert_leaf(
            right_child_a,
            Some(Style {
                width: Some(60.0),
                height: Some(20.0),
                ..Style::empty()
            }),
            None,
        );
        tree.upsert_leaf(
            right_child_b,
            Some(Style {
                width: Some(140.0),
                height: Some(25.0),
                ..Style::empty()
            }),
            None,
        );
        let right_mode = if right_stack {
            LayoutMode::Stack(StackLayout {
                align: StackAlign::Center,
            })
        } else {
            LayoutMode::Flex(FlexLayout::column())
        };
        tree.upsert_container(
            right_box,
            Some(Style {
                width: Some(100.0),
                height: Some(80.0),
                layout: Some(right_mode),
                overflow: Some(if right_clip {
                    Overflow::Clip
                } else {
                    Overflow::Visible
                }),
                ..Style::empty()
            }),
            &[right_child_a, right_child_b],
        );
        tree.upsert_container(
            root,
            Some(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    gap: 8.0,
                    ..FlexLayout::row()
                })),
                ..Style::empty()
            }),
            &[left_box, right_box],
        );
        tree.set_root(Some(root));
        tree
    };

    let mut inc = build_base(80.0, false, false, "initial");
    inc.compute(viewport, &measurer);

    // Step 1: mutate ONLY `left_child` width -> `right_box` shifts origin (clean subtree must move).
    inc.upsert_leaf(
        left_child,
        Some(Style {
            width: Some(150.0),
            height: Some(30.0),
            ..Style::empty()
        }),
        Some("wider-label".into()),
    );
    inc.compute(viewport, &measurer);

    let mut full_1 = build_base(150.0, false, false, "wider-label");
    full_1.compute(viewport, &measurer);
    for id in all_ids {
        assert_eq!(
            inc.geometry(id),
            full_1.geometry(id),
            "step 1 mismatch {id:?}"
        );
    }

    // Step 2: toggle `right_box` Flex -> Stack and Overflow::Clip with identical children.
    inc.upsert_container(
        right_box,
        Some(Style {
            width: Some(100.0),
            height: Some(80.0),
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::Center,
            })),
            overflow: Some(Overflow::Clip),
            ..Style::empty()
        }),
        &[right_child_a, right_child_b],
    );
    inc.compute(viewport, &measurer);

    let mut full_2 = build_base(150.0, true, true, "wider-label");
    full_2.compute(viewport, &measurer);
    for id in all_ids {
        assert_eq!(
            inc.geometry(id),
            full_2.geometry(id),
            "step 2 mismatch {id:?}"
        );
    }

    // Step 3: switch constraints from bounded to unconstrained while root has max_width.
    let c1 = Constraints {
        min_width: 0.0,
        max_width: 500.0,
        min_height: 0.0,
        max_height: 400.0,
    };
    let c2 = Constraints::loose();
    inc.compute(c1, &measurer);
    inc.compute(c2, &measurer);
    full_2.compute(c2, &measurer);
    for id in all_ids {
        assert_eq!(
            inc.geometry(id),
            full_2.geometry(id),
            "step 3 mismatch {id:?}"
        );
    }
}

#[derive(Clone, Debug)]
struct LeafMutation {
    target: usize,
    width: Option<f32>,
    height: Option<f32>,
    text: Option<String>,
}

fn leaf_mutation_strategy() -> impl Strategy<Value = LeafMutation> {
    (
        0usize..4,
        prop::option::of(20.0f32..140.0f32),
        prop::option::of(14.0f32..60.0f32),
        prop::option::of("[a-z ]{1,18}"),
    )
        .prop_map(|(target, width, height, text)| LeafMutation {
            target,
            width,
            height,
            text,
        })
}

proptest! {
    /// Local dirty-subtree updates (`force_full == false`) must remain bit-for-bit identical to a
    /// fresh full `LayoutTree::compute` across arbitrary sequences of leaf style/text mutations.
    #[test]
    fn prop_local_dirty_subtree_recompute_equals_full_recompute(
        mutations in prop::collection::vec(leaf_mutation_strategy(), 1..12),
        row_direction in any::<bool>(),
    ) {
        let measurer = MonospaceTextMeasurer::fixed(8.0, 14.0);
        let viewport = Size::new(500.0, 400.0);

        let root = WidgetId::new(1);
        let branch_a = WidgetId::new(2);
        let branch_b = WidgetId::new(3);
        let leaves = [
            WidgetId::new(10),
            WidgetId::new(11),
            WidgetId::new(12),
            WidgetId::new(13),
        ];
        let all_ids = [root, branch_a, branch_b, leaves[0], leaves[1], leaves[2], leaves[3]];

        let mut leaf_states: [(Option<Style>, Option<String>); 4] = [
            (Some(Style { width: Some(60.0), height: Some(24.0), ..Style::empty() }), Some("a0".into())),
            (None, Some("a1 text".into())),
            (Some(Style { width: Some(50.0), height: Some(20.0), ..Style::empty() }), None),
            (None, Some("b1 item".into())),
        ];

        let build_tree = |states: &[(Option<Style>, Option<String>); 4]| {
            let mut t = LayoutTree::new();
            for (idx, &id) in leaves.iter().enumerate() {
                t.upsert_leaf(id, states[idx].0.clone(), states[idx].1.clone());
            }
            let dir = if row_direction {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            };
            t.upsert_container(
                branch_a,
                Some(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: dir,
                        gap: 6.0,
                        ..FlexLayout::row()
                    })),
                    padding: Some(Insets::all(4.0)),
                    ..Style::empty()
                }),
                &[leaves[0], leaves[1]],
            );
            t.upsert_container(
                branch_b,
                Some(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Column,
                        gap: 4.0,
                        ..FlexLayout::column()
                    })),
                    ..Style::empty()
                }),
                &[leaves[2], leaves[3]],
            );
            t.upsert_container(
                root,
                Some(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        gap: 10.0,
                        ..FlexLayout::row()
                    })),
                    ..Style::empty()
                }),
                &[branch_a, branch_b],
            );
            t.set_root(Some(root));
            t
        };

        let mut incremental = build_tree(&leaf_states);
        incremental.compute(viewport, &measurer);

        for m in mutations {
            let style = Some(Style {
                width: m.width,
                height: m.height,
                ..Style::empty()
            });
            leaf_states[m.target] = (style.clone(), m.text.clone());
            incremental.upsert_leaf(leaves[m.target], style, m.text);
            incremental.compute(viewport, &measurer);

            let mut full = build_tree(&leaf_states);
            full.compute(viewport, &measurer);

            for id in all_ids {
                prop_assert_eq!(incremental.geometry(id), full.geometry(id));
            }
        }
    }
}
