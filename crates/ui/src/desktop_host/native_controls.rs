//! Unified `.native()` control snapshot collection, inbound event dispatch, and
//! [`NativeIslandManager::sync_controls`] coordination on [`DesktopApp`] (ADR-0041).

use ironside_core::component::Event;
use ironside_core::geometry::Rect;
use ironside_core::native_control::{NativeControlEvent, NativeControlSnapshot};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;
use ironside_platform::{NativeControlState, NativeIslandManager, NativeViewHost};

use super::DesktopApp;

impl DesktopApp {
    /// Collects all live `.native()` control widgets in logical viewport coordinates, applying
    /// ancestor scroll offsets, viewport safe-area/keyboard offsets, and active overlay occlusion.
    pub fn collect_native_controls(&self) -> Vec<NativeControlSnapshot> {
        let runtime = &self.runtime;
        let Some(tree) = runtime.widget_tree() else {
            return Vec::new();
        };
        let layout = &self.layout;
        let (vp_x, vp_y) = runtime.viewport_offset();

        let mut all_widgets = Vec::new();
        collect_widgets(tree, tree.root_id(), &mut all_widgets);

        let mut has_modal_overlay = self.has_modal_overlay();
        let mut overlay_rects: Vec<Rect<f32>> = self.non_modal_overlay_rects();
        let mut bottom_dock_top_y: Option<f32> = None;
        let viewport_h = self.logical_size.height;
        for &widget in &all_widgets {
            if let WidgetKind::Overlay(spec) = widget.kind() {
                if spec.modal {
                    has_modal_overlay = true;
                } else if let Some(geom) = layout.geometry(widget.id())
                    && geom.rect.width > 0.0
                    && geom.rect.height > 0.0
                {
                    overlay_rects.push(geom.rect);
                }
            } else if widget.style().and_then(|s| s.position)
                == Some(ironside_core::style::Position::Absolute)
                && let Some(geom) = layout.geometry(widget.id())
            {
                let screen_y = geom.rect.y + vp_y;
                if geom.rect.height > 0.0 && screen_y > viewport_h * 0.55 {
                    bottom_dock_top_y = Some(match bottom_dock_top_y {
                        Some(prev) => prev.min(screen_y),
                        None => screen_y,
                    });
                }
            }
        }

        let mut out = Vec::new();
        for widget in all_widgets {
            let Some(desc) = widget.semantics().and_then(|s| s.native_control.as_ref()) else {
                continue;
            };
            let Some(geom) = layout.geometry(widget.id()) else {
                continue;
            };
            let (sx, sy, under_overlay, clip_rect) =
                ancestor_scroll_and_clip(runtime, tree, layout, widget.id(), (vp_x, vp_y));
            let rect = if under_overlay {
                Rect::new(
                    geom.rect.x - sx,
                    geom.rect.y - sy,
                    geom.rect.width,
                    geom.rect.height,
                )
            } else {
                Rect::new(
                    geom.rect.x + vp_x - sx,
                    geom.rect.y + vp_y - sy,
                    geom.rect.width,
                    geom.rect.height,
                )
            };
            let mut effective_clip = clip_rect.unwrap_or(rect);
            if !under_overlay && let Some(dock_y) = bottom_dock_top_y {
                let clip_bottom = (effective_clip.y + effective_clip.height).min(dock_y);
                effective_clip.height = (clip_bottom - effective_clip.y).max(0.0);
            }
            let visible_box = rect_intersection(rect, effective_clip);
            let occluded = !under_overlay
                && (has_modal_overlay || overlay_rects.iter().any(|ov| rects_intersect(rect, *ov)));

            out.push(NativeControlSnapshot {
                id: widget.id().as_u64(),
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                clip_x: effective_clip.x,
                clip_y: effective_clip.y,
                clip_width: effective_clip.width,
                clip_height: effective_clip.height,
                visible: !occluded && visible_box.is_some_and(|b| b.height >= 4.0),
                occluded,
                descriptor: desc.clone(),
            });
        }
        out
    }

    /// Dispatches an inbound [`NativeControlEvent`] from an OS host control back into `Runtime`,
    /// flushing reactive updates and marking redraw.
    pub fn dispatch_native_control_event(&mut self, mut event: NativeControlEvent) -> bool {
        if event.widget_id().as_u64() == 0
            && let Some(root_id) = self.runtime.widget_tree().map(WidgetTree::root_id)
        {
            event = match event {
                NativeControlEvent::SelectionChanged {
                    value, revision, ..
                } => NativeControlEvent::SelectionChanged {
                    widget_id: root_id,
                    value,
                    revision,
                },
                other => other,
            };
        }
        let _ = self.runtime.dispatch_event(Event::NativeControl(event));
        let changed = self.flush_changes();
        self.request_redraw();
        changed
    }

    /// Reconciles all live `.native()` controls against `manager` with overlay occlusion protection,
    /// then drains inbound host control events and dispatches them back into `Runtime`.
    pub fn sync_native_controls<H: NativeViewHost>(
        &mut self,
        manager: &mut NativeIslandManager<H>,
    ) -> Vec<NativeControlEvent> {
        let snapshots = self.collect_native_controls();
        self.sync_native_control_snapshots(manager, snapshots)
    }

    /// Same as [`Self::sync_native_controls`], reusing a pre-collected snapshot list to avoid
    /// walking the widget tree twice per frame.
    pub fn sync_native_control_snapshots<H: NativeViewHost>(
        &mut self,
        manager: &mut NativeIslandManager<H>,
        snapshots: Vec<NativeControlSnapshot>,
    ) -> Vec<NativeControlEvent> {
        let desired: Vec<NativeControlState> = snapshots
            .into_iter()
            .map(|snap| {
                NativeControlState::new(
                    WidgetId::new(snap.id),
                    Rect::new(snap.x, snap.y, snap.width, snap.height),
                    snap.descriptor,
                )
                .with_visible(snap.visible)
            })
            .collect();
        let _ = manager.sync_controls(
            &desired,
            self.has_modal_overlay(),
            &self.non_modal_overlay_rects(),
        );

        let events = manager.process_control_events();
        for event in &events {
            let _ = self.dispatch_native_control_event(event.clone());
        }
        events
    }
}

pub(crate) fn collect_widgets<'a>(tree: &'a WidgetTree, id: WidgetId, out: &mut Vec<&'a Widget>) {
    let Some(widget) = tree.get(id) else {
        return;
    };
    out.push(widget);
    for &child_id in widget.children() {
        collect_widgets(tree, child_id, out);
    }
}

fn ancestor_scroll_and_clip(
    runtime: &Runtime,
    tree: &WidgetTree,
    layout: &LayoutTree,
    node_id: WidgetId,
    vp_offset: (f32, f32),
) -> (f32, f32, bool, Option<Rect<f32>>) {
    let mut ancestors = Vec::new();
    let mut cur = tree.get(node_id).and_then(Widget::parent);
    while let Some(anc_id) = cur {
        let Some(anc) = tree.get(anc_id) else {
            break;
        };
        ancestors.push(anc);
        if matches!(anc.kind(), WidgetKind::Overlay(_)) {
            break;
        }
        cur = anc.parent();
    }
    ancestors.reverse();

    let under_overlay = ancestors
        .first()
        .is_some_and(|w| matches!(w.kind(), WidgetKind::Overlay(_)));
    let (base_x, base_y) = if under_overlay { (0.0, 0.0) } else { vp_offset };

    let mut sx = 0.0_f32;
    let mut sy = 0.0_f32;
    let mut clip: Option<Rect<f32>> = None;

    for anc in ancestors {
        if let Some(tr) = anc.style().and_then(|s| s.transform) {
            sx -= tr.e;
            sy -= tr.f;
        }
        let clips = anc.style().is_some_and(|s| {
            s.effective_overflow_x().clips_children() || s.effective_overflow_y().clips_children()
        });
        if clips && let Some(geom) = layout.geometry(anc.id()) {
            let anc_rect = Rect::new(
                geom.rect.x + base_x - sx,
                geom.rect.y + base_y - sy,
                geom.rect.width,
                geom.rect.height,
            );
            clip = Some(match clip {
                Some(prev) => rect_intersection(prev, anc_rect)
                    .unwrap_or_else(|| Rect::new(anc_rect.x, anc_rect.y, 0.0, 0.0)),
                None => anc_rect,
            });
        }
        if anc.style().is_some_and(|s| {
            s.effective_overflow_x().is_scrollable() || s.effective_overflow_y().is_scrollable()
        }) {
            let off = runtime.scroll_offset(anc.id());
            sx += off.x;
            sy += off.y;
        }
    }
    (sx, sy, under_overlay, clip)
}

fn rect_intersection(a: Rect<f32>, b: Rect<f32>) -> Option<Rect<f32>> {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    if right > left && bottom > top {
        Some(Rect::new(left, top, right - left, bottom - top))
    } else {
        None
    }
}

fn rects_intersect(a: Rect<f32>, b: Rect<f32>) -> bool {
    a.width > 0.0
        && a.height > 0.0
        && b.width > 0.0
        && b.height > 0.0
        && a.x < b.x + b.width
        && a.x + a.width > b.x
        && a.y < b.y + b.height
        && a.y + a.height > b.y
}
