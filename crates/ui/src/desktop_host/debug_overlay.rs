//! Built-in F12 in-process debug overlay, remote Inspector node highlight, and headless
//! `UiDebugSnapshot` / `TreeDoctor` diagnostics integration (ADR-0019 §§5, 8, 9).

use std::collections::VecDeque;
use std::time::Duration;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::{Border, BorderStyle, Color, TextModifiers};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;

use super::DesktopApp;

impl DesktopApp {
    pub fn toggle_debug_overlay(&mut self) -> bool {
        let enabled = self.debug_overlay.toggle();
        self.mark_needs_redraw();
        enabled
    }

    pub fn debug_overlay_enabled(&self) -> bool {
        self.debug_overlay.is_enabled()
    }

    /// Exports a headless JSON snapshot of the mounted widget tree, layout bounds, focus,
    /// overlays, and (when `feature = "debug"` is enabled) automated `TreeDoctor` findings.
    pub fn debug_snapshot_json(&self) -> String {
        #[cfg(feature = "debug")]
        {
            let snapshot = ironside_devtools::capture_ui_snapshot(
                &self.runtime,
                &self.layout,
                self.logical_size,
            );
            let findings = ironside_devtools::TreeDoctor::diagnose(&snapshot);
            serde_json::json!({
                "snapshot": snapshot,
                "doctor_findings": findings,
            })
            .to_string()
        }
        #[cfg(not(feature = "debug"))]
        {
            let widget_count = self.runtime.widget_tree().map_or(0, |t| t.len());
            let focused_widget = self.runtime.focused_widget().map(|id| id.as_u64());
            let overlay_count = self.runtime.overlay_stack().len();
            serde_json::json!({
                "viewport": [self.logical_size.width, self.logical_size.height],
                "scale_factor": self.scale_factor,
                "widget_count": widget_count,
                "focused_widget": focused_widget,
                "overlay_count": overlay_count,
            })
            .to_string()
        }
    }

    /// Runs headless [`ironside_devtools::TreeDoctor`] diagnostics on the current widget/layout tree.
    #[cfg(feature = "debug")]
    pub fn diagnose_ui(&self) -> Vec<ironside_devtools::DoctorFinding> {
        let snapshot =
            ironside_devtools::capture_ui_snapshot(&self.runtime, &self.layout, self.logical_size);
        ironside_devtools::TreeDoctor::diagnose(&snapshot)
    }
}

const MAX_FRAME_SAMPLES: usize = 30;

/// Per-window runtime diagnostic overlay toggled via Shift+F12 or
/// [`super::DesktopApp::toggle_debug_overlay`].
#[derive(Debug, Default)]
pub struct DebugOverlayState {
    enabled: bool,
    last_frame_time: Option<Duration>,
    frame_ms_samples: VecDeque<f32>,
}

impl DebugOverlayState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.last_frame_time = None;
            self.frame_ms_samples.clear();
        }
    }

    pub fn toggle(&mut self) -> bool {
        let next = !self.enabled;
        self.set_enabled(next);
        next
    }

    pub fn record_frame_timestamp(&mut self, now: Duration) {
        if !self.enabled {
            return;
        }
        if let Some(prev) = self.last_frame_time {
            let dt_ms = now.saturating_sub(prev).as_secs_f32() * 1000.0;
            if dt_ms > 0.0 && dt_ms < 5000.0 {
                if self.frame_ms_samples.len() >= MAX_FRAME_SAMPLES {
                    self.frame_ms_samples.pop_front();
                }
                self.frame_ms_samples.push_back(dt_ms);
            }
        }
        self.last_frame_time = Some(now);
    }

    pub fn average_fps(&self) -> f32 {
        if self.frame_ms_samples.is_empty() {
            return 0.0;
        }
        let avg_ms =
            self.frame_ms_samples.iter().sum::<f32>() / (self.frame_ms_samples.len() as f32);
        if avg_ms > 0.0 { 1000.0 / avg_ms } else { 0.0 }
    }

    /// Appends remote Inspector highlight, hovered/focused layout outlines, and the F12 HUD onto
    /// `scene`; under `feature = "debug"`, publishes the live headless snapshot and runs
    /// `TreeDoctor` on demand only when the F12 overlay is visible or an Inspector is attached.
    pub fn append_to_scene(&self, runtime: &Runtime, layout: &LayoutTree, scene: &mut RenderScene) {
        #[cfg(feature = "debug")]
        let doctor_count = {
            let needs_snapshot = self.enabled || ironside_devtools::has_active_inspector();
            let count = if needs_snapshot {
                let viewport = runtime
                    .widget_tree()
                    .and_then(|t| layout.geometry(t.root_id()))
                    .map(|g| ironside_core::geometry::Size::new(g.rect.width, g.rect.height))
                    .unwrap_or_else(|| ironside_core::geometry::Size::new(0.0, 0.0));
                let snapshot = ironside_devtools::capture_ui_snapshot(runtime, layout, viewport);
                let count = ironside_devtools::TreeDoctor::diagnose(&snapshot).len();
                ironside_devtools::publish_ui_snapshot(snapshot);
                count
            } else {
                0
            };
            let _ = ironside_devtools::flush_frame();

            // Render read-only remote Inspector highlight box (ADR-0019 §5).
            if let Some(target_raw) = ironside_devtools::highlighted_widget() {
                let target_id = ironside_core::types::WidgetId::new(target_raw);
                if let Some(geom) = layout.geometry(target_id) {
                    scene.add_draw_call(DrawCall::Rectangle {
                        rect: geom.rect,
                        color: Color::rgba(232, 121, 249, 44),
                        corner_radius: 2.0,
                        border: Some(Border {
                            width: 2.5,
                            color: Color::rgba(217, 70, 239, 255),
                            style: BorderStyle::Dashed,
                        }),
                    });
                }
            }
            count
        };
        #[cfg(not(feature = "debug"))]
        let doctor_count: usize = 0;

        if !self.enabled {
            return;
        }

        let draw_call_count = scene.draw_calls.len();
        let widget_count = runtime.widget_tree().map_or(0, |t| t.len());
        let overlay_count = runtime.overlay_stack().len();

        // Highlight innermost hovered widget box in cyan.
        let hovered_id = runtime.hovered_widgets().last().copied();
        if let Some(hid) = hovered_id
            && let Some(geom) = layout.geometry(hid)
        {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: geom.rect,
                color: Color::rgba(56, 189, 248, 28),
                corner_radius: 0.0,
                border: Some(Border {
                    width: 1.5,
                    color: Color::rgba(56, 189, 248, 220),
                    style: BorderStyle::Solid,
                }),
            });
        }

        // Highlight focused widget box in amber.
        let focused_id = runtime.focused_widget();
        let mut focus_desc = "none".to_string();
        if let Some(fid) = focused_id {
            if let Some(geom) = layout.geometry(fid) {
                scene.add_draw_call(DrawCall::Rectangle {
                    rect: geom.rect,
                    color: Color::rgba(250, 204, 21, 24),
                    corner_radius: 0.0,
                    border: Some(Border {
                        width: 2.0,
                        color: Color::rgba(250, 204, 21, 240),
                        style: BorderStyle::Solid,
                    }),
                });
            }
            if let Some(sem) = runtime.get_widget(fid).and_then(|w| w.semantics()) {
                focus_desc = format!("{} ({:?})", sem.key.as_str(), sem.role);
            } else {
                focus_desc = format!("Widget({})", fid.as_u64());
            }
        }

        let fps = self.average_fps();
        let lines = [
            format!(
                "IRONSIDE INSPECTOR (F12) | FPS: {fps:.1} | Widgets: {widget_count} | Calls: {draw_call_count} | Overlays: {overlay_count} | Doctor: {doctor_count}"
            ),
            format!("Focus: {focus_desc}"),
        ];
        let hud_rect = Rect::new(8.0, 8.0, 580.0, 44.0);
        scene.add_draw_call(DrawCall::Rectangle {
            rect: hud_rect,
            color: Color::rgba(15, 23, 42, 224),
            corner_radius: 6.0,
            border: Some(Border {
                width: 1.0,
                color: Color::rgba(56, 189, 248, 180),
                style: BorderStyle::Solid,
            }),
        });
        for (idx, line) in lines.iter().enumerate() {
            scene.add_styled_text(
                Point::new(hud_rect.x + 10.0, hud_rect.y + 6.0 + (idx as f32) * 16.0),
                line.clone(),
                if idx == 0 {
                    Color::rgb(125, 211, 252)
                } else {
                    Color::rgb(253, 224, 71)
                },
                12.0,
                if idx == 0 {
                    TextModifiers::BOLD
                } else {
                    TextModifiers::NONE
                },
            );
        }
    }
}
