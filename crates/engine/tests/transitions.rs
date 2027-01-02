use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::Arc;
use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Size, Transform};
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{
    Color, FlexLayout, LayoutDirection, LayoutMode, Style, StyleTransition, TransitionEasing,
};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{
    DisplayRefreshRate, Easing, Keyframe, KeyframeTrack, ReducedMotionPolicy, Runtime,
    SpringConfig, StaggerDirection, StaggerSequence, TransitionSpec,
};
use ironside_reactivity::Signal;

struct Dummy;
impl Component for Dummy {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text("anim")
    }
}

#[test]
fn transitions_interpolate_color_size_opacity_and_clear_next_deadline_when_done() {
    let mut rt = Runtime::new();
    let id = rt.mount(Dummy);
    rt.set_display_refresh_rate(DisplayRefreshRate::Hz120);

    rt.advance_time(Duration::from_millis(100));
    rt.start_scalar_transition(
        id,
        "opacity",
        0.0,
        1.0,
        TransitionSpec::new(Duration::from_millis(200), Easing::Linear),
    );
    rt.start_color_transition(
        id,
        "background",
        Color::rgba(0, 0, 0, 255),
        Color::rgba(200, 100, 50, 255),
        TransitionSpec::new(Duration::from_millis(200), Easing::EaseInOut),
    );

    assert!(rt.has_active_transitions());
    assert_eq!(
        rt.next_deadline_ns(),
        Some(100_000_000 + DisplayRefreshRate::Hz120.frame_interval_ns())
    );
    // Compositor-only properties mark compositor dirty while skipping layout relayout.
    let dirty = rt.take_motion_dirty_state();
    assert!(dirty.is_compositor_only());

    // Midpoint (t = 0.5 -> EaseInOut(0.5) = 0.5)
    rt.advance_time(Duration::from_millis(200));
    let op = rt.sample_scalar_transition(id, "opacity").unwrap();
    assert!((op - 0.5).abs() < 1e-4);
    assert_eq!(
        rt.sample_color_transition(id, "background"),
        Some(Color::rgba(100, 50, 25, 255))
    );
    assert!(rt.has_active_transitions());
    assert_eq!(
        rt.next_deadline_ns(),
        Some(200_000_000 + DisplayRefreshRate::Hz120.frame_interval_ns())
    );

    // After completion (t >= 300ms): transitions pruned, next_deadline stops (zero idle frames).
    rt.advance_time(Duration::from_millis(300));
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);
    assert_eq!(rt.next_deadline(), None);
    assert_eq!(rt.next_deadline_ms(), None);
}

#[test]
fn adaptive_refresh_rates_60_to_240hz_and_velocity_inheriting_spring_retarget() {
    let mut rt = Runtime::new();
    let id = rt.mount(Dummy);

    for rate in [
        DisplayRefreshRate::Hz60,
        DisplayRefreshRate::Hz90,
        DisplayRefreshRate::Hz120,
        DisplayRefreshRate::Hz144,
        DisplayRefreshRate::Hz240,
    ] {
        rt.set_display_refresh_rate(rate);
        let base_ns = rt.now_ns();
        rt.start_scalar_transition(
            id,
            "translate_x",
            0.0,
            100.0,
            TransitionSpec::new(Duration::from_millis(300), Easing::Linear),
        );
        assert_eq!(
            rt.next_deadline_ns(),
            Some(base_ns + rate.frame_interval_ns())
        );
        rt.advance_to_ns(base_ns + 350_000_000);
        assert_eq!(rt.next_deadline_ns(), None);
    }

    // Interruptible velocity-inheriting spring retargeting:
    let start_ns = rt.now_ns();
    rt.start_spring_transition(id, "translate_y", 0.0, 200.0, SpringConfig::snappy());
    rt.advance_to_ns(start_ns + 40_000_000);
    let mid_pos = rt.sample_scalar_transition(id, "translate_y").unwrap();
    let mid_vel = rt.sample_spring_velocity(id, "translate_y").unwrap();
    assert!(mid_pos > 10.0 && mid_pos < 190.0);
    assert!(
        mid_vel > 0.0,
        "spring must have positive velocity mid-flight"
    );

    // Retarget back to 0.0 mid-flight: position and velocity must stay continuous (no teleport).
    let retarget_ns = rt.now_ns();
    rt.start_spring_transition(id, "translate_y", 0.0, 0.0, SpringConfig::snappy());
    let after_pos = rt.sample_scalar_transition(id, "translate_y").unwrap();
    let after_vel = rt.sample_spring_velocity(id, "translate_y").unwrap();
    assert!((after_pos - mid_pos).abs() < 0.05);
    assert!((after_vel - mid_vel).abs() < 1.0);

    // Settles cleanly and drops deadline to None.
    rt.advance_to_ns(retarget_ns + 2_000_000_000);
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);
}

#[test]
fn keyframes_stagger_compositor_layer_skip_and_reduced_motion_downgrade() {
    let mut rt = Runtime::new();
    let id = rt.mount(Dummy);

    // Keyframe + stagger schedule:
    let track = KeyframeTrack::new(
        Duration::from_millis(200),
        vec![
            Keyframe::new(0.0, 0.0),
            Keyframe::new(0.5, 50.0),
            Keyframe::new(1.0, 100.0),
        ],
    );
    rt.start_keyframe_scalar(id, "opacity", track);
    let _ = rt.take_motion_dirty_state();
    rt.advance_to_ns(100_000_000);
    assert!((rt.sample_scalar_transition(id, "opacity").unwrap() - 50.0).abs() < 1e-3);
    assert!(rt.take_motion_dirty_state().is_compositor_only());

    // Layout property marks layout_dirty = true:
    rt.start_scalar_transition(
        id,
        "width",
        100.0,
        200.0,
        TransitionSpec::new(Duration::from_millis(100), Easing::Linear),
    );
    assert!(rt.take_motion_dirty_state().layout_dirty);

    // Stagger choreography:
    let seq = StaggerSequence::new(1, Duration::from_millis(100), Duration::from_millis(25))
        .with_direction(StaggerDirection::Forward);
    rt.start_stagger_scalar(&[(id, 0.0, 1.0)], "alpha", seq);
    assert!(rt.has_active_transitions());

    // Global prefers-reduced-motion automatically degrades displacement/spring to instant
    // and caps cross-fade under ShortCrossFade (or 0ms under Instant).
    rt.set_reduced_motion_policy(ReducedMotionPolicy::ShortCrossFade {
        max_duration: Duration::from_millis(50),
    });
    rt.set_reduced_motion(true);
    let t0 = rt.now_ns();
    rt.start_scalar_transition(
        id,
        "translate_x",
        0.0,
        300.0,
        TransitionSpec::new(Duration::from_millis(400), Easing::EaseOut),
    );
    assert_eq!(rt.sample_scalar_transition(id, "translate_x"), Some(300.0));
    rt.start_spring_transition(id, "scale", 0.5, 1.0, SpringConfig::bouncy());
    assert_eq!(rt.sample_scalar_transition(id, "scale"), Some(1.0));
    rt.start_scalar_transition(
        id,
        "opacity",
        0.0,
        1.0,
        TransitionSpec::new(Duration::from_millis(400), Easing::EaseInOut),
    );
    rt.advance_to_ns(t0 + 60_000_000);
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);
}

struct DeclarativeTransformScene {
    active: Signal<bool>,
}

impl Component for DeclarativeTransformScene {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let on = self.active.get();
        let tr = Some(StyleTransition::new(200, TransitionEasing::Linear));

        let translate_box = WidgetNode::container(vec![]).with_style(Style {
            width: Some(40.0),
            height: Some(20.0),
            background_color: Some(Color::rgb(220, 40, 40)),
            transform: Some(if on {
                Transform::translate(100.0, 40.0)
            } else {
                Transform::identity()
            }),
            transition: tr,
            ..Style::default()
        });

        let scale_box = WidgetNode::container(vec![]).with_style(Style {
            width: Some(40.0),
            height: Some(20.0),
            background_color: Some(Color::rgb(40, 200, 60)),
            transform: Some(if on {
                Transform::scale(2.0, 2.0)
            } else {
                Transform::scale(1.0, 1.0)
            }),
            transition: tr,
            ..Style::default()
        });

        let rotate_box = WidgetNode::container(vec![]).with_style(Style {
            width: Some(40.0),
            height: Some(20.0),
            background_color: Some(Color::rgb(40, 80, 220)),
            transform: Some(if on {
                Transform::rotate(FRAC_PI_2)
            } else {
                Transform::identity()
            }),
            transition: tr,
            ..Style::default()
        });

        let arrow = Arc::new(VectorGraphicData {
            title: "Arrow".into(),
            description: None,
            view_box: [0.0, 0.0, 20.0, 20.0],
            primitives: vec![VectorPrimitive::Rect {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 20.0,
                rx: None,
                ry: None,
                fill: Some(VectorColor::fixed(Color::white())),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            }],
        });
        let rtl_icon = WidgetNode::vector_graphic(arrow).with_style(Style {
            width: Some(20.0),
            height: Some(20.0),
            auto_flip_rtl: Some(true),
            transform: Some(if on {
                Transform::translate(30.0, 0.0)
            } else {
                Transform::identity()
            }),
            transition: tr,
            ..Style::default()
        });

        WidgetNode::container(vec![translate_box, scale_box, rotate_box, rtl_icon]).with_style(
            Style {
                layout: Some(LayoutMode::Flex(FlexLayout::row())),
                direction: Some(LayoutDirection::Rtl),
                width: Some(200.0),
                height: Some(60.0),
                ..Style::default()
            },
        )
    }
}

fn find_rect_transform(scene: &ironside_core::scene::RenderScene, color: Color) -> Transform {
    let idx = scene
        .draw_calls
        .iter()
        .position(|c| matches!(c, DrawCall::Rectangle { color: c_col, .. } if *c_col == color))
        .expect("rectangle draw call must exist");
    scene
        .draw_transform_for(idx)
        .unwrap_or_else(Transform::identity)
}

fn find_vg_draw(
    scene: &ironside_core::scene::RenderScene,
) -> (ironside_core::geometry::Rect<f32>, Transform) {
    let (idx, rect) = scene
        .draw_calls
        .iter()
        .enumerate()
        .find_map(|(i, c)| match c {
            DrawCall::VectorGraphic { rect, .. } => Some((i, *rect)),
            _ => None,
        })
        .expect("vector graphic draw call must exist");
    let tr = scene
        .draw_transform_for(idx)
        .unwrap_or_else(Transform::identity);
    (rect, tr)
}

#[test]
fn declarative_transform_transition_samples_interpolated_draw_transforms_in_scene() {
    let active = Signal::new(false);
    let mut rt = Runtime::new();
    rt.mount(DeclarativeTransformScene { active });

    let measurer = MonospaceTextMeasurer::default();
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(200.0, 60.0)), &measurer);

    let red = Color::rgb(220, 40, 40);
    let green = Color::rgb(40, 200, 60);
    let blue = Color::rgb(40, 80, 220);

    // Trigger declarative transform changes at t = 0ms.
    active.set(true);
    rt.update();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(200.0, 60.0)), &measurer);

    // At t = 0ms: scene must still emit start transforms (not snap immediately to endpoints).
    let start_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("start scene");
    let t_start_translate = find_rect_transform(&start_scene, red);
    assert_eq!(t_start_translate, Transform::identity());
    let (vg_rect, vg_start_tr) = find_vg_draw(&start_scene);
    assert_eq!(vg_start_tr, Transform::flip_horizontal_in_rect(vg_rect));

    // At midpoint t = 100ms (progress = 0.5): draw_transforms must hold smooth intermediate values.
    rt.advance_time(Duration::from_millis(100));
    assert!(rt.has_active_transitions());
    let mid_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("midpoint scene");

    let mid_translate = find_rect_transform(&mid_scene, red);
    assert!(
        (mid_translate.e - 50.0).abs() < 1e-3 && (mid_translate.f - 20.0).abs() < 1e-3,
        "expected translate midpoint (50, 20), got {mid_translate:?}"
    );

    let mid_scale = find_rect_transform(&mid_scene, green);
    assert!(
        (mid_scale.a - 1.5).abs() < 1e-3 && (mid_scale.d - 1.5).abs() < 1e-3,
        "expected scale midpoint (1.5, 1.5), got {mid_scale:?}"
    );

    let mid_rotate = find_rect_transform(&mid_scene, blue);
    let (sin45, cos45) = FRAC_PI_4.sin_cos();
    assert!(
        (mid_rotate.a - cos45).abs() < 1e-3
            && (mid_rotate.b - sin45).abs() < 1e-3
            && (mid_rotate.c + sin45).abs() < 1e-3
            && (mid_rotate.d - cos45).abs() < 1e-3,
        "expected 45-deg rotate midpoint, got {mid_rotate:?}"
    );

    // RTL auto-flipped VectorGraphic must compose animated translate(15, 0) over flip_horizontal_in_rect.
    let (vg_mid_rect, vg_mid_tr) = find_vg_draw(&mid_scene);
    let expected_mid_e = 2.0 * vg_mid_rect.x + vg_mid_rect.width + 15.0;
    assert_eq!(vg_mid_tr.a, -1.0);
    assert_eq!(vg_mid_tr.d, 1.0);
    assert!(
        (vg_mid_tr.e - expected_mid_e).abs() < 1e-3,
        "expected RTL animated e={expected_mid_e}, got {vg_mid_tr:?}"
    );

    // After completion (t = 250ms): transitions finish and scene converges to exact endpoints.
    rt.advance_time(Duration::from_millis(250));
    assert!(!rt.has_active_transitions());
    let end_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("end scene");

    let end_translate = find_rect_transform(&end_scene, red);
    assert_eq!(end_translate, Transform::translate(100.0, 40.0));

    let end_scale = find_rect_transform(&end_scene, green);
    assert_eq!(end_scale, Transform::scale(2.0, 2.0));

    let end_rotate = find_rect_transform(&end_scene, blue);
    let (sin90, cos90) = FRAC_PI_2.sin_cos();
    assert!(
        (end_rotate.a - cos90).abs() < 1e-5
            && (end_rotate.b - sin90).abs() < 1e-5
            && (end_rotate.c + sin90).abs() < 1e-5
            && (end_rotate.d - cos90).abs() < 1e-5,
        "expected final 90-deg rotation, got {end_rotate:?}"
    );

    let (vg_end_rect, vg_end_tr) = find_vg_draw(&end_scene);
    let expected_end_e = 2.0 * vg_end_rect.x + vg_end_rect.width + 30.0;
    assert_eq!(vg_end_tr.a, -1.0);
    assert!((vg_end_tr.e - expected_end_e).abs() < 1e-3);
}
