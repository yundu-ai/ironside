use std::time::Duration;

use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect};
use ironside_core::native_control::NativeControlEvent;
use ironside_core::scene::DrawCall;
use ironside_core::style::{
    Color, FlexLayout, LayoutMode, Overflow, Position, StackAlign, StackLayout, Style,
};
use ironside_core::text::TextEditor;
use ironside_engine::layout::SceneBuilder;
use ironside_platform::{MockNativeViewHost, NativeHostCall, NativeIslandManager};
use ironside_reactivity::Signal;
use ironside_ui::app_controller::{SafeAreaInsets, TouchPhase};
use ironside_widget::{Switch, TextInput};

use super::{collect_platform_states, make_editor, mount_headless};

struct NativeOverlayPage {
    show_modal: Signal<bool>,
    show_popover: Signal<bool>,
    text: Signal<TextEditor>,
    enabled: Signal<bool>,
}

impl Component for NativeOverlayPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = vec![
            WidgetNode::component(TextInput::new(self.text).width(220.0).native()),
            WidgetNode::container(Vec::new()).with_style(Style {
                height: Some(120.0),
                flex_shrink: Some(0.0),
                ..Style::empty()
            }),
            WidgetNode::component(Switch::new("Toggle", self.enabled).native()),
        ];
        if self.show_modal.get() {
            children.push(WidgetNode::overlay(
                OverlaySpec::modal(),
                WidgetNode::container(vec![WidgetNode::text("Approval")]).with_style(Style {
                    width: Some(240.0),
                    height: Some(120.0),
                    ..Style::empty()
                }),
            ));
        }
        if self.show_popover.get() {
            children.push(WidgetNode::overlay(
                OverlaySpec::menu(Point::new(10.0, 10.0)),
                WidgetNode::container(vec![WidgetNode::text("Menu")]).with_style(Style {
                    width: Some(120.0),
                    height: Some(40.0),
                    ..Style::empty()
                }),
            ));
        }
        WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(400.0),
            height: Some(320.0),
            ..Style::empty()
        })
    }
}

#[test]
fn overlay_occlusion_hides_and_restores_native_controls_for_modal_and_non_modal() {
    let show_modal = Signal::new(false);
    let show_popover = Signal::new(false);
    let text = make_editor("preserve me");
    let mut ctrl = mount_headless(
        NativeOverlayPage {
            show_modal,
            show_popover,
            text,
            enabled: Signal::new(true),
        },
        400,
        320,
        1.0,
    );
    let mut mgr = NativeIslandManager::new(MockNativeViewHost::new());
    let base_states = collect_platform_states(&ctrl);
    assert_eq!(base_states.len(), 2);
    let (input_id, switch_id) = (base_states[0].id, base_states[1].id);
    mgr.sync_controls(&base_states, false, &[]).expect("mount");
    mgr.host_mut()
        .push_control_event(NativeControlEvent::Focused {
            widget_id: input_id,
        });
    let _ = mgr.process_control_events();
    mgr.host_mut().clear_calls();

    // Non-modal popover overlaps only top TextInput -> blurs & hides TextInput, keeps Switch visible.
    show_popover.set(true);
    let _ = ctrl.sync_if_dirty();
    let _ = ctrl.render_frame();
    let pop = ctrl.collect_native_controls();
    assert!(
        !pop.iter()
            .find(|c| c.id == input_id.as_u64())
            .unwrap()
            .visible
    );
    assert!(
        pop.iter()
            .find(|c| c.id == switch_id.as_u64())
            .unwrap()
            .visible
    );
    let app_ref = ctrl.app().unwrap();
    mgr.sync_controls(
        &base_states,
        app_ref.has_modal_overlay(),
        &app_ref.non_modal_overlay_rects(),
    )
    .expect("popover sync");
    assert_eq!(mgr.native_focused(), None);
    assert!(mgr.host().calls().iter().any(|c| matches!(
        c,
        NativeHostCall::Blur { id } if *id == input_id
    )));
    assert!(mgr.host().calls().iter().any(|c| matches!(
        c,
        NativeHostCall::UpsertControl { state } if state.id == input_id && !state.visible
    )));

    // Modal overlay hides ALL controls; dismissing restores both without destroying them.
    show_popover.set(false);
    show_modal.set(true);
    let _ = ctrl.sync_if_dirty();
    let _ = ctrl.render_frame();
    assert!(ctrl.collect_native_controls().iter().all(|c| !c.visible));

    show_modal.set(false);
    let _ = ctrl.sync_if_dirty();
    let _ = ctrl.render_frame();
    assert!(ctrl.collect_native_controls().iter().all(|c| c.visible));
    assert_eq!(text.get().text, "preserve me");
    assert_eq!(mgr.live_control_count(), 2);
}

struct ScrollAndTabBarScaffold;

impl Component for ScrollAndTabBarScaffold {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let rows: Vec<WidgetNode> = (0..24)
            .map(|i| {
                WidgetNode::container(vec![WidgetNode::text(format!("Row {i}"))]).with_style(
                    Style {
                        height: Some(56.0),
                        width_percent: Some(100.0),
                        flex_shrink: Some(0.0),
                        background_color: Some(Color::rgb(235, 238, 244)),
                        ..Style::empty()
                    },
                )
            })
            .collect();
        let scroll_y = WidgetNode::container(rows).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width_percent: Some(100.0),
            height_percent: Some(100.0),
            min_height: Some(0.0),
            overflow_y: Some(Overflow::Auto),
            ..Style::empty()
        });
        let horiz_strip =
            WidgetNode::container(vec![WidgetNode::container(Vec::new()).with_style(Style {
                width: Some(600.0),
                height: Some(24.0),
                flex_shrink: Some(0.0),
                background_color: Some(Color::rgb(200, 120, 80)),
                ..Style::empty()
            })])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::row())),
                width: Some(200.0),
                height: Some(24.0),
                overflow_x: Some(Overflow::Auto),
                ..Style::empty()
            });
        let clipped_box =
            WidgetNode::container(vec![WidgetNode::container(Vec::new()).with_style(Style {
                width: Some(240.0),
                height: Some(40.0),
                background_color: Some(Color::rgb(80, 160, 220)),
                ..Style::empty()
            })])
            .with_style(Style {
                width: Some(120.0),
                height: Some(32.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            });
        let fixed_tab_bar =
            WidgetNode::container(vec![WidgetNode::text("TabBar")]).with_style(Style {
                position: Some(Position::Absolute),
                inset: Some(Insets::new(None, Some(16.0), Some(20.0), Some(16.0))),
                height: Some(58.0),
                background_color: Some(Color::rgb(20, 24, 32)),
                ..Style::empty()
            });
        WidgetNode::container(vec![scroll_y, horiz_strip, clipped_box, fixed_tab_bar]).with_style(
            Style {
                layout: Some(LayoutMode::Stack(StackLayout {
                    align: StackAlign::TopStart,
                })),
                width_percent: Some(100.0),
                height_percent: Some(100.0),
                ..Style::empty()
            },
        )
    }
}

#[test]
fn scroll_overflow_axes_emit_exact_clip_bounds_and_touch_scroll_preserves_safe_area_and_tabbar() {
    let mut ctrl = mount_headless(ScrollAndTabBarScaffold, 1179, 2556, 3.0);
    ctrl.set_safe_area_insets(SafeAreaInsets::new(59.0, 0.0, 34.0, 0.0));
    let _ = ctrl.render_frame();

    let (scroll_id, tabbar_id, tabbar_rect_before) =
        {
            let app = ctrl.app().unwrap();
            let tree = app.runtime().widget_tree().unwrap();
            let layout = app.layout();
            let ch = tree.root().children();
            let scene = SceneBuilder::build_for_runtime(app.runtime(), layout).expect("scene");
            let clips: Vec<Rect<f32>> = scene
                .draw_calls
                .iter()
                .filter_map(|c| match c {
                    DrawCall::PushClip(clip) => Some(clip.rect),
                    _ => None,
                })
                .collect();
            let pops = scene
                .draw_calls
                .iter()
                .filter(|c| matches!(c, DrawCall::PopClip))
                .count();
            assert_eq!(clips.len(), pops);
            assert!(clips.len() >= 3);
            for (cid, exp_w) in [(ch[1], 200.0_f32), (ch[2], 120.0_f32)] {
                let g = layout.geometry(cid).unwrap().rect;
                assert!((g.width - exp_w).abs() < 1.0);
                assert!(clips.iter().any(|r| {
                    (r.width - g.width).abs() < 1.0 && (r.height - g.height).abs() < 1.0
                }));
            }
            (ch[0], ch[3], layout.geometry(ch[3]).unwrap().rect)
        };

    let _ = ctrl.on_touch_at(TouchPhase::Down, 600.0, 1500.0, Duration::from_millis(10));
    assert!(ctrl.on_touch_at(TouchPhase::Move, 600.0, 1200.0, Duration::from_millis(26)));
    assert!(ctrl.on_touch_at(TouchPhase::Move, 600.0, 900.0, Duration::from_millis(42)));
    let _ = ctrl.on_touch_at(TouchPhase::Up, 600.0, 900.0, Duration::from_millis(58));
    let _ = ctrl.render_frame();

    let app = ctrl.app().unwrap();
    assert!(app.runtime().scroll_offset(scroll_id).y > 80.0);
    assert!((app.runtime().viewport_offset().1 - 59.0).abs() < 1e-3);
    assert_eq!(
        app.layout().geometry(tabbar_id).unwrap().rect,
        tabbar_rect_before
    );
}
