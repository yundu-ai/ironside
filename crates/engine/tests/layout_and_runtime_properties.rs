//! Property tests for `ironside-engine` layout & runtime invariants and historical bug regressions
//! (commit `762ae1f`: `Constraints::has_fixed_*`, explicit-width text wrapping, `TextMeasurer`
//! cache invalidation; plus `sync_changes` equivalence, `hit_test` oracle, cycle safety, and
//! cascading `Runtime::update` convergence).

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::style::{
    FlexDirection, FlexLayout, LayoutMode, Overflow, StackAlign, StackLayout, Style,
};
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::{Runtime, WidgetChanges};
use ironside_reactivity::{Signal, signal};
use proptest::prelude::*;

fn f32_edge_strategy() -> impl Strategy<Value = f32> {
    prop_oneof![
        Just(0.0f32),
        Just(-0.0f32),
        Just(f32::INFINITY),
        Just(f32::NEG_INFINITY),
        Just(f32::NAN),
        -500.0f32..1000.0f32,
    ]
}

#[derive(Clone, Debug)]
struct ItemSpec {
    key: u8,
    text: String,
    visible: bool,
    width: f32,
    height: f32,
}

struct DynamicListApp {
    items: Signal<Vec<ItemSpec>>,
    clip_parent: Signal<bool>,
    use_stack: Signal<bool>,
}

struct DynamicRow {
    item: ItemSpec,
}

impl Component for DynamicRow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(self.item.visible);
        if !self.item.visible {
            WidgetNode::empty()
        } else {
            WidgetNode::text(self.item.text.clone()).with_style(Style {
                width: Some(self.item.width),
                height: Some(self.item.height),
                ..Style::empty()
            })
        }
    }
}

impl Component for DynamicListApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let items = self.items.get();
        let clip = self.clip_parent.get();
        let stack = self.use_stack.get();
        let children = items
            .into_iter()
            .map(|item| WidgetNode::keyed_component(format!("k-{}", item.key), DynamicRow { item }))
            .collect();
        let layout = if stack {
            LayoutMode::Stack(StackLayout {
                align: StackAlign::Center,
            })
        } else {
            LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 4.0,
                ..FlexLayout::column()
            })
        };
        WidgetNode::container(children).with_style(Style {
            layout: Some(layout),
            overflow: Some(if clip {
                Overflow::Clip
            } else {
                Overflow::Visible
            }),
            padding: Some(Insets::all(4.0)),
            ..Style::empty()
        })
    }
}

fn item_spec_strategy() -> impl Strategy<Value = ItemSpec> {
    (
        0u8..8,
        "[a-z0-9 ]{0,14}",
        any::<bool>(),
        0.0f32..120.0f32,
        0.0f32..40.0f32,
    )
        .prop_map(|(key, text, visible, width, height)| ItemSpec {
            key,
            text,
            visible,
            width,
            height,
        })
}

/// Independent brute-force painter's-order reference oracle for `LayoutTree::hit_test`.
fn reference_hit_test(
    tree: &WidgetTree,
    layout: &LayoutTree,
    point: Point<f32>,
) -> Option<WidgetId> {
    fn contains(r: Rect<f32>, p: Point<f32>) -> bool {
        r.width > 0.0
            && r.height > 0.0
            && p.x >= r.x
            && p.x < r.x + r.width
            && p.y >= r.y
            && p.y < r.y + r.height
    }
    fn intersect(a: Rect<f32>, b: Rect<f32>) -> Option<Rect<f32>> {
        let l = a.x.max(b.x);
        let t = a.y.max(b.y);
        let r = (a.x + a.width).min(b.x + b.width);
        let bt = (a.y + a.height).min(b.y + b.height);
        if r - l > 0.0 && bt - t > 0.0 {
            Some(Rect::new(l, t, r - l, bt - t))
        } else {
            None
        }
    }
    fn visit(
        tree: &WidgetTree,
        layout: &LayoutTree,
        id: WidgetId,
        point: Point<f32>,
        clip: Option<Rect<f32>>,
        out: &mut Option<WidgetId>,
    ) {
        let Some(w) = tree.get(id) else { return };
        match w.kind() {
            WidgetKind::Empty => {}
            WidgetKind::Component => {
                if let Some(&child) = w.children().first() {
                    visit(tree, layout, child, point, clip, out);
                }
            }
            WidgetKind::Container | WidgetKind::Text(_) | WidgetKind::Placeholder { .. } => {
                let Some(g) = layout.geometry(id) else { return };
                if contains(g.rect, point) && clip.is_none_or(|c| contains(c, point)) {
                    *out = Some(id);
                }
                let next_clip = if w.style().and_then(|s| s.overflow) == Some(Overflow::Clip) {
                    let eff = match clip {
                        Some(pc) => match intersect(pc, g.rect) {
                            Some(x) => x,
                            None => return,
                        },
                        None => g.rect,
                    };
                    Some(eff)
                } else {
                    clip
                };
                for &child in w.children() {
                    visit(tree, layout, child, point, next_clip, out);
                }
            }
        }
    }

    let mut winner = None;
    visit(tree, layout, tree.root_id(), point, None, &mut winner);
    winner
}

proptest! {
    /// Regression for commit `762ae1f`: `Constraints::has_fixed_width/height` must never treat
    /// `f32::INFINITY == f32::INFINITY` or `NaN` as fixed bounds.
    #[test]
    fn prop_constraints_has_fixed_rejects_non_finite(
        min_w in f32_edge_strategy(),
        max_w in f32_edge_strategy(),
        min_h in f32_edge_strategy(),
        max_h in f32_edge_strategy(),
    ) {
        let c = Constraints {
            min_width: min_w,
            max_width: max_w,
            min_height: min_h,
            max_height: max_h,
        };
        prop_assert_eq!(
            c.has_fixed_width(),
            min_w.is_finite() && max_w.is_finite() && min_w == max_w
        );
        prop_assert_eq!(
            c.has_fixed_height(),
            min_h.is_finite() && max_h.is_finite() && min_h == max_h
        );
    }

    /// Regression for commit `762ae1f`: explicit-width text wraps to its declared width even inside
    /// a wider container, and narrower explicit width never decreases wrapped height.
    #[test]
    fn prop_explicit_width_text_wrapping_bounds_and_monotonicity(
        text in "[a-z ]{1,48}",
        narrow_w in 16.0f32..80.0f32,
        extra_w in 0.0f32..160.0f32,
    ) {
        let wide_w = narrow_w + extra_w;
        let measurer = MonospaceTextMeasurer::fixed(8.0, 14.0);
        let viewport = Constraints::bounded(640.0, 480.0);

        let compute_h = |w: f32| {
            let mut layout = LayoutTree::new();
            let root = WidgetId::new(1);
            let leaf = WidgetId::new(2);
            layout.upsert_leaf(
                leaf,
                Some(Style {
                    width: Some(w),
                    ..Style::empty()
                }),
                Some(text.clone()),
            );
            layout.upsert_container(root, None, &[leaf]);
            layout.set_root(Some(root));
            layout.compute(viewport, &measurer);
            layout.geometry(leaf).unwrap().rect
        };

        let narrow_rect = compute_h(narrow_w);
        let wide_rect = compute_h(wide_w);
        prop_assert!((narrow_rect.width - narrow_w).abs() < 1e-3);
        prop_assert!((wide_rect.width - wide_w).abs() < 1e-3);
        prop_assert!(
            narrow_rect.height + 1e-3 >= wide_rect.height,
            "narrow_h={} < wide_h={} for text={:?} narrow_w={} wide_w={}",
            narrow_rect.height,
            wide_rect.height,
            text,
            narrow_w,
            wide_w
        );
    }

    /// Regression for commit `762ae1f`: switching `TextMeasurer` metrics on an existing `LayoutTree`
    /// must produce exact same geometry as computing on a brand-new `LayoutTree`.
    #[test]
    fn prop_text_measurer_switch_invalidates_cache_identically_to_fresh_tree(
        text in "[A-Za-z0-9 ]{1,30}",
        cw1 in 4.0f32..14.0f32,
        lh1 in 10.0f32..24.0f32,
        cw2 in 4.0f32..14.0f32,
        lh2 in 10.0f32..24.0f32,
    ) {
        let m1 = MonospaceTextMeasurer::fixed(cw1, lh1);
        let m2 = MonospaceTextMeasurer::fixed(cw2, lh2);
        let viewport = Size::new(200.0, 200.0);

        let build = || {
            let mut tree = LayoutTree::new();
            let root = WidgetId::new(1);
            let leaf = WidgetId::new(2);
            tree.upsert_leaf(leaf, None, Some(text.clone()));
            tree.upsert_container(root, None, &[leaf]);
            tree.set_root(Some(root));
            (tree, leaf)
        };

        let (mut reused, leaf) = build();
        reused.compute(viewport, &m1);
        reused.compute(viewport, &m2);

        let (mut fresh, fresh_leaf) = build();
        fresh.compute(viewport, &m2);

        prop_assert_eq!(reused.geometry(leaf), fresh.geometry(fresh_leaf));
    }

    /// Incremental `LayoutTree::sync_changes` must stay geometrically identical to full
    /// `sync_widget_tree`, and `LayoutTree::hit_test` must match the brute-force painter's-order
    /// oracle across arbitrary points (including half-open boundaries, zero-area nodes, and clips).
    #[test]
    fn prop_incremental_sync_and_hit_test_match_reference_oracle(
        initial in prop::collection::vec(item_spec_strategy(), 0..8),
        updated in prop::collection::vec(item_spec_strategy(), 0..8),
        clip_a in any::<bool>(),
        clip_b in any::<bool>(),
        stack_a in any::<bool>(),
        stack_b in any::<bool>(),
        probe_points in prop::collection::vec((-10.0f32..160.0f32, -10.0f32..160.0f32), 1..20),
    ) {
        let items_sig = signal(initial);
        let clip_sig = signal(clip_a);
        let stack_sig = signal(stack_a);

        let mut rt = Runtime::new();
        let latest_changes = Rc::new(RefCell::new(WidgetChanges::default()));
        let sink = Rc::clone(&latest_changes);
        let _sub = rt.subscribe_changes(move |c| *sink.borrow_mut() = c.clone());

        rt.mount(DynamicListApp {
            items: items_sig.clone(),
            clip_parent: clip_sig.clone(),
            use_stack: stack_sig.clone(),
        });

        let measurer = MonospaceTextMeasurer::fixed(8.0, 14.0);
        let viewport = Size::new(140.0, 120.0);

        let mut inc_layout = LayoutTree::new();
        inc_layout.sync_widget_tree(rt.widget_tree().unwrap());
        inc_layout.compute(viewport, &measurer);

        // Apply mutations & incremental sync
        items_sig.set(updated);
        clip_sig.set(clip_b);
        stack_sig.set(stack_b);
        rt.update();

        let tree = rt.widget_tree().unwrap();
        let changes = latest_changes.borrow().clone();
        inc_layout.sync_changes(tree, &changes);
        inc_layout.compute(viewport, &measurer);

        // Full rebuild oracle
        let mut full_layout = LayoutTree::new();
        full_layout.sync_widget_tree(tree);
        full_layout.compute(viewport, &measurer);

        // Exact geometric equivalence on every node in WidgetTree
        fn assert_geom_eq(
            tree: &WidgetTree,
            id: WidgetId,
            inc: &LayoutTree,
            full: &LayoutTree,
        ) {
            assert_eq!(inc.geometry(id), full.geometry(id), "geometry mismatch at {id:?}");
            if let Some(w) = tree.get(id) {
                for &child in w.children() {
                    assert_geom_eq(tree, child, inc, full);
                }
            }
        }
        assert_geom_eq(tree, tree.root_id(), &inc_layout, &full_layout);

        // Hit-test equivalence against independent reference oracle (including exact rect edges)
        let mut all_probes: Vec<Point<f32>> = probe_points
            .into_iter()
            .map(|(x, y)| Point::new(x, y))
            .collect();
        if let Some(root_g) = inc_layout.geometry(tree.root_id()) {
            all_probes.push(Point::new(root_g.rect.x, root_g.rect.y));
            all_probes.push(Point::new(
                root_g.rect.x + root_g.rect.width,
                root_g.rect.y + root_g.rect.height,
            ));
        }
        for p in all_probes {
            prop_assert_eq!(
                inc_layout.hit_test(tree, p),
                reference_hit_test(tree, &full_layout, p),
                "hit_test mismatch at {:?}",
                p
            );
        }

        // Focus invariant: focused_widget is always None or present in WidgetTree
        if let Some(fid) = rt.focused_widget() {
            prop_assert!(rt.get_widget(fid).is_some());
        }
    }
}

/// Regression for Counterexample #7: direct `LayoutTree::upsert_container` calls with self-cycles,
/// mutual cycles, or duplicate child IDs must never stack-overflow `compute`.
#[test]
fn layout_tree_upsert_container_rejects_cycles_and_duplicates_safely() {
    let mut layout = LayoutTree::new();
    let a = WidgetId::new(1);
    let b = WidgetId::new(2);
    let c = WidgetId::new(3);

    layout.upsert_leaf(c, None, Some("leaf".into()));
    layout.upsert_container(b, None, &[c, c]); // duplicate child
    layout.upsert_container(a, None, &[a, b, b]); // self-cycle + duplicate
    layout.upsert_container(b, None, &[c, a]); // ancestor cycle b -> a -> b
    layout.set_root(Some(a));

    let measurer = MonospaceTextMeasurer::fixed(8.0, 14.0);
    layout.compute(Size::new(200.0, 100.0), &measurer);

    assert!(layout.geometry(a).is_some());
    assert!(layout.geometry(b).is_some());
    assert!(layout.geometry(c).is_some());
}

/// Regression for Counterexample #6: cascading signal writes triggered during `on_mount` / `build`
/// converge within a single `Runtime::update()` call rather than leaving stale dirty widgets.
#[test]
fn runtime_update_converges_cascading_signal_writes_within_single_update() {
    struct CascadeChild {
        trigger: Signal<bool>,
        derived: Signal<i32>,
    }

    impl Component for CascadeChild {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::text(format!("derived={}", self.derived.get()))
        }

        fn on_mount(&mut self) {
            if self.trigger.get() {
                self.derived.set(42);
            }
        }
    }

    struct CascadeRoot {
        trigger: Signal<bool>,
        derived: Signal<i32>,
    }

    impl Component for CascadeRoot {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            if self.trigger.get() {
                WidgetNode::container(vec![WidgetNode::component(CascadeChild {
                    trigger: self.trigger.clone(),
                    derived: self.derived.clone(),
                })])
            } else {
                WidgetNode::container(vec![WidgetNode::text("idle")])
            }
        }
    }

    let trigger = signal(false);
    let derived = signal(0);
    let mut rt = Runtime::new();
    let root_id = rt.mount(CascadeRoot {
        trigger: trigger.clone(),
        derived: derived.clone(),
    });

    trigger.set(true);
    rt.update();

    let child_id = rt.get_widget(root_id).unwrap().children()[0];
    let child_widget = rt.get_widget(child_id).unwrap();
    assert_eq!(
        child_widget.kind(),
        &WidgetKind::Text("derived=42".to_string())
    );
}
