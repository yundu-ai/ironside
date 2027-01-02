//! Input dispatch, viewport metric normalization, and per-session `NativeControlGuard`
//! reconciliation helpers for [`super::PreviewIpcBridge`].

use ironside_core::geometry::{Insets, Point, Size};
use ironside_core::native_control::{NativeControlGuard, NativeControlSnapshot};
use ironside_core::types::WidgetId;
use ironside_devtools::preview::{PreviewInputEvent, PreviewPointerKind, ViewportMetrics};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::{
    Event, ImeEventKind, Modifiers as KeyModifiers, PointerButton, PointerEvent, PointerEventKind,
    PointerType, ScrollDelta, WheelEvent,
};

use super::super::DesktopApp;

#[cfg(feature = "app-controller")]
use {
    super::super::a11y::DesktopA11yBridge,
    crate::app_controller::{MultiViewportPreviewRunner, RemoteViewportSpec, TouchPhase},
    ironside_core::viewport::TargetPlatform,
};

#[cfg(feature = "app-controller")]
pub(super) fn viewport_metrics_to_spec(vp: &ViewportMetrics) -> RemoteViewportSpec {
    let pos = |v: f32| if v.is_finite() && v > 0.0 { v } else { 1.0 };
    RemoteViewportSpec {
        logical_width: vp.logical_width.max(1.0),
        logical_height: vp.logical_height.max(1.0),
        scale_factor: pos(vp.scale_factor),
        safe_area: vp.safe_area.map(non_neg),
        target_platform: TargetPlatform::from_str_lossy(&vp.platform),
        dark_mode: vp.dark_mode,
        font_scale: pos(vp.font_scale).clamp(0.5, 3.0),
        reduce_motion: vp.reduce_motion,
    }
}

#[cfg(feature = "app-controller")]
pub(super) fn dispatch_runner_input(
    r: &mut MultiViewportPreviewRunner,
    sid: u64,
    ev: PreviewInputEvent,
) {
    use PreviewInputEvent as E;
    use PreviewPointerKind as P;
    let _ = match ev {
        E::Pointer {
            kind, position: p, ..
        } => {
            let phase = match kind {
                P::Down => TouchPhase::Down,
                P::Move => TouchPhase::Move,
                P::Up => TouchPhase::Up,
                P::Cancel => TouchPhase::Cancel,
            };
            r.dispatch_touch(sid, phase, p.x, p.y)
        }
        E::Scroll {
            position: p,
            delta_x: dx,
            delta_y: dy,
        } => r.dispatch_scroll(sid, p.x, p.y, dx, dy),
        E::ImePreedit { text, cursor } => r.dispatch_ime_preedit(sid, &text, cursor),
        E::ImeCommit { text } => r.dispatch_ime_commit(sid, &text),
        E::KeyboardHeight { height } => r.set_keyboard_height(sid, height),
        E::NativeControl { event } => r.dispatch_native_control_envelope(sid, event),
        E::Hardware { .. } => false,
    };
}

pub(super) fn sync_desktop_kernel(app: &mut DesktopApp, force: bool) -> (bool, Option<u64>) {
    #[cfg(feature = "app-controller")]
    if let Some(DesktopA11yBridge::Kernel { sync, .. }) = app.a11y.as_ref() {
        let synced = if force {
            sync.sync_now()
        } else {
            sync.sync_if_dirty()
        };
        return (synced, Some(sync.revision().value()));
    }
    let _ = (app, force);
    (false, None)
}

pub(super) fn sync_scratch_layout(
    app: &DesktopApp,
    scratch: &mut LayoutTree,
    vp: &ViewportMetrics,
) -> Insets<f32> {
    let [t, r, b, l] = vp.safe_area.map(non_neg);
    let size = Size::new(
        (vp.logical_width - l - r).max(1.0),
        (vp.logical_height - t - b).max(1.0),
    );
    if let Some(tree) = app.runtime().widget_tree() {
        scratch.sync_widget_tree(tree);
        scratch.compute(size, &app.measurer);
    }
    Insets::new(t, r, b, l)
}

pub(super) fn reconcile_desktop_controls(
    guard: &mut NativeControlGuard,
    app: &DesktopApp,
) -> Vec<NativeControlSnapshot> {
    let mut controls = app.collect_native_controls();
    let _ = guard.reconcile_snapshots(&mut controls, |wid: WidgetId| {
        app.runtime()
            .widget_tree()
            .and_then(|tree| tree.get(wid))
            .and_then(|w| w.semantic_key().map(|k| k.as_str().to_string()))
    });
    controls
}

pub(super) fn dispatch_standalone_input(
    app: &mut DesktopApp,
    scratch: &LayoutTree,
    guard: &mut NativeControlGuard,
    safe: Insets<f32>,
    ev: PreviewInputEvent,
) {
    use PreviewInputEvent as E;
    use PreviewPointerKind as P;
    let _ = match ev {
        E::Pointer {
            kind, position: p, ..
        } => {
            let pos = Point::new(p.x - safe.left, p.y - safe.top);
            let mapped = match kind {
                P::Down => PointerEventKind::Down,
                P::Move => PointerEventKind::Move,
                P::Up => PointerEventKind::Up,
                P::Cancel => PointerEventKind::Cancel,
            };
            let hit = app.runtime().hit_test_with_overlays(scratch, pos);
            if mapped == PointerEventKind::Down {
                let focus = hit.and_then(|id| app.runtime().nearest_focusable(id));
                let _ = app.runtime_mut().set_focus_with_layout(scratch, focus);
            }
            let root = app
                .runtime()
                .widget_tree()
                .map_or(WidgetId::new(0), |t| t.root().id());
            let mut pe =
                PointerEvent::down(hit.unwrap_or(root), (pos.x, pos.y), PointerButton::Left);
            pe.kind = mapped;
            pe.pointer_type = PointerType::Touch;
            pe.click_count = u8::from(mapped == PointerEventKind::Down);
            app.runtime_mut()
                .dispatch_pointer_with_layout(scratch, hit, pe)
                .is_ok()
        }
        E::Scroll {
            position: p,
            delta_x: dx,
            delta_y: dy,
        } => {
            let pos = Point::new(p.x - safe.left, p.y - safe.top);
            app.runtime()
                .hit_test_with_overlays(scratch, pos)
                .is_some_and(|widget_id| {
                    let we = WheelEvent {
                        widget_id,
                        position: (pos.x, pos.y),
                        delta: ScrollDelta::Pixels(dx, dy),
                        modifiers: KeyModifiers::default(),
                    };
                    app.runtime_mut().dispatch_event(Event::Wheel(we)).is_ok()
                })
        }
        E::ImePreedit { text, cursor } => app.handle_ime(ImeEventKind::Preedit {
            text,
            cursor: cursor.map(|c| (c, c)),
        }),
        E::ImeCommit { text } => app.handle_ime(ImeEventKind::Commit(text)),
        E::NativeControl { event } => {
            if guard.validate_inbound(&event).is_accepted() {
                app.dispatch_native_control_event(event.event)
            } else {
                false
            }
        }
        E::KeyboardHeight { .. } | E::Hardware { .. } => false,
    };
}

fn non_neg(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}
