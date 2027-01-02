use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::{Clip, DrawCall, RenderScene};
use ironside_core::style::{Color, Overflow, Style};
use ironside_engine::dirty_diff::{DEFAULT_MAX_DIRTY_RECTS, diff_render_scenes};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_widget::controls::data::VariableHeightIndex;
use proptest::prelude::*;

// ---------------------------------------------------------------------------
// 1. dirty_diff flat fast-path vs full stack-aware oracle equivalence
// ---------------------------------------------------------------------------

fn build_flat_scene(rects: &[(f32, f32, f32, f32, u8)]) -> RenderScene {
    let mut scene = RenderScene::new();
    for &(x, y, w, h, c) in rects {
        scene.draw_calls.push(DrawCall::Rectangle {
            rect: Rect::new(x, y, w, h),
            color: Color::rgba(c, c.wrapping_mul(3), c.wrapping_mul(7), 255),
            corner_radius: 4.0,
            border: None,
        });
    }
    scene
}

fn wrap_with_viewport_clip(scene: &RenderScene, vp: Size<f32>) -> RenderScene {
    let mut wrapped = RenderScene::new();
    wrapped.draw_calls.push(DrawCall::PushClip(Clip {
        rect: Rect::new(0.0, 0.0, vp.width, vp.height),
        corner_radius: 0.0,
    }));
    wrapped.draw_calls.extend(scene.draw_calls.iter().cloned());
    wrapped.draw_calls.push(DrawCall::PopClip);
    wrapped
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn prop_dirty_diff_flat_fast_path_matches_full_oracle(
        items in proptest::collection::vec(
            (0.0f32..400.0, 0.0f32..400.0, 4.0f32..80.0, 4.0f32..80.0, any::<u8>()),
            1..30,
        ),
        mut_idx in 0usize..30,
        mode in 0u8..4,
        dx in -20.0f32..20.0,
    ) {
        let vp = Size::new(500.0, 500.0);
        let prev = build_flat_scene(&items);
        let mut next_items = items.clone();
        let idx = mut_idx % next_items.len();
        match mode {
            0 => {}
            1 => {
                next_items[idx].0 = (next_items[idx].0 + dx).clamp(0.0, 420.0);
                next_items[idx].4 = next_items[idx].4.wrapping_add(1);
            }
            2 => {
                next_items.insert(idx, (12.0, 18.0, 30.0, 24.0, 99));
            }
            _ => {
                if next_items.len() > 1 {
                    next_items.remove(idx);
                }
            }
        }
        let next = build_flat_scene(&next_items);

        let fast = diff_render_scenes(Some(&prev), &next, vp, DEFAULT_MAX_DIRTY_RECTS);
        let prev_wrapped = wrap_with_viewport_clip(&prev, vp);
        let next_wrapped = wrap_with_viewport_clip(&next, vp);
        let oracle = diff_render_scenes(
            Some(&prev_wrapped),
            &next_wrapped,
            vp,
            DEFAULT_MAX_DIRTY_RECTS,
        );
        prop_assert_eq!(fast, oracle);
    }

    // -----------------------------------------------------------------------
    // 2. overflow-x / overflow-y independent clipping & balanced clip stack
    // -----------------------------------------------------------------------
    #[test]
    fn prop_overflow_axes_emit_balanced_clips(
        ox in prop_oneof![Just(Overflow::Visible), Just(Overflow::Clip), Just(Overflow::Auto)],
        oy in prop_oneof![Just(Overflow::Visible), Just(Overflow::Clip), Just(Overflow::Auto)],
        child_count in 1usize..12,
    ) {
        struct ClipBox {
            ox: Overflow,
            oy: Overflow,
            child_count: usize,
        }
        impl Component for ClipBox {
            fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
                let kids = (0..self.child_count)
                    .map(|i| {
                        WidgetNode::text(format!("row-{i}"))
                            .with_style(Style::empty().width(180.0).height(40.0))
                    })
                    .collect();
                WidgetNode::container(kids).with_style(Style {
                    width: Some(120.0),
                    height: Some(100.0),
                    overflow_x: Some(self.ox),
                    overflow_y: Some(self.oy),
                    ..Style::default()
                })
            }
        }

        let mut rt = Runtime::new();
        rt.mount(ClipBox { ox, oy, child_count });
        let mut layout = LayoutTree::new();
        let measurer = MonospaceTextMeasurer::default();
        layout.sync_widget_tree(rt.widget_tree().expect("mounted"));
        layout.compute(Constraints::bounded(200.0, 200.0), &measurer);
        let scene = SceneBuilder::build(rt.widget_tree().expect("tree"), &layout);

        let mut depth: i32 = 0;
        let mut push_count = 0usize;
        for call in &scene.draw_calls {
            match call {
                DrawCall::PushClip(_) => {
                    depth += 1;
                    push_count += 1;
                }
                DrawCall::PopClip => {
                    depth -= 1;
                    prop_assert!(depth >= 0, "PopClip underflowed clip stack");
                }
                _ => {}
            }
        }
        prop_assert_eq!(depth, 0, "unbalanced PushClip/PopClip stack");
        let expects_clip = !matches!(ox, Overflow::Visible) || !matches!(oy, Overflow::Visible);
        prop_assert_eq!(push_count > 0, expects_clip);
    }

    // -----------------------------------------------------------------------
    // 5. VariableHeightIndex Fenwick Tree vs naive O(N) prefix-sum oracle
    // -----------------------------------------------------------------------
    #[test]
    fn prop_variable_height_index_matches_naive_oracle(
        initial_heights in proptest::collection::vec(16.0f32..160.0, 1..64),
        updates in proptest::collection::vec((0usize..64, 16.0f32..160.0), 0..32),
        scroll_ratio in 0.0f32..1.0,
        viewport_h in 80.0f32..600.0,
        overscan in 0usize..5,
    ) {
        let len = initial_heights.len();
        let mut oracle = initial_heights.clone();
        let mut idx = VariableHeightIndex::new(len, 40.0);
        for (i, &h) in initial_heights.iter().enumerate() {
            idx.set_measured_height(i, h);
        }
        for (raw_i, h) in updates {
            let i = raw_i % len;
            oracle[i] = h;
            idx.set_measured_height(i, h);
        }

        let mut running = 0.0f32;
        for (i, &h) in oracle.iter().enumerate() {
            prop_assert!((idx.offset_of(i) - running).abs() < 1e-1);
            prop_assert!((idx.height_of(i) - h).abs() < 1e-3);
            running += h;
        }
        prop_assert!((idx.total_height() - running).abs() < 1e-1);

        let scroll_y = scroll_ratio * idx.max_scroll_offset(viewport_h);
        let range = idx.visible_range(scroll_y, viewport_h, overscan);
        prop_assert!(range.start <= range.end && range.end <= len);
        if running > 0.0 {
            prop_assert!(!range.is_empty());
        }
    }
}
