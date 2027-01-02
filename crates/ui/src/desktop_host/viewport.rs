//! Safe-area layout constraint helpers and `viewport_offset` inverse pointer mapping for `DesktopApp`.

use ironside_core::geometry::{Insets, Point, Size};

use super::DesktopApp;

impl DesktopApp {
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.runtime.set_reduced_motion(enabled);
        if self.runtime.has_visual_dirty() {
            self.mark_needs_redraw();
        }
    }

    pub fn reduced_motion(&self) -> bool {
        self.runtime.reduced_motion()
    }

    pub fn set_display_refresh_rate(&mut self, rate: ironside_engine::runtime::DisplayRefreshRate) {
        self.runtime.set_display_refresh_rate(rate);
    }

    pub fn set_adaptive_refresh_rate(&mut self) {
        self.runtime.set_adaptive_refresh_rate();
    }

    pub fn cursor_shape(&self) -> ironside_core::style::CursorShape {
        self.runtime.hovered_cursor()
    }

    /// Updates four-sided safe-area insets applied as root layout bounds padding.
    pub fn set_safe_area_insets(&mut self, insets: Insets<f32>) {
        let sanitized = Insets::new(
            if insets.top.is_finite() {
                insets.top.max(0.0)
            } else {
                0.0
            },
            if insets.right.is_finite() {
                insets.right.max(0.0)
            } else {
                0.0
            },
            if insets.bottom.is_finite() {
                insets.bottom.max(0.0)
            } else {
                0.0
            },
            if insets.left.is_finite() {
                insets.left.max(0.0)
            } else {
                0.0
            },
        );
        if self.safe_area != sanitized {
            self.safe_area = sanitized;
            let layout_size = self.effective_layout_size();
            if self.runtime.widget_tree().is_some()
                && layout_size.width > 0.0
                && layout_size.height > 0.0
            {
                self.layout.compute(layout_size, &self.measurer);
                self.layout_compute_count = self.layout_compute_count.saturating_add(1);
                if self.runtime.clamp_scroll_offsets(&self.layout) {
                    let _ = self.runtime.take_dirty_flags();
                }
            }
            self.mark_needs_redraw();
        }
    }

    pub fn safe_area_insets(&self) -> Insets<f32> {
        self.safe_area
    }

    /// Returns logical layout dimensions after deducting four-sided safe-area insets.
    pub(super) fn effective_layout_size(&self) -> Size<f32> {
        Size::new(
            (self.logical_size.width - self.safe_area.left - self.safe_area.right).max(1.0),
            (self.logical_size.height - self.safe_area.top - self.safe_area.bottom).max(1.0),
        )
    }

    /// Maps physical pointer coordinates into logical layout space, applying the exact inverse of
    /// `Runtime::viewport_offset` so hit-test regions match rendered pixels 1:1.
    pub(super) fn logical_content_point(&self, physical_x: f64, physical_y: f64) -> Point<f32> {
        let raw = self.logical_point(physical_x, physical_y);
        let (vx, vy) = self.runtime.viewport_offset();
        Point::new(raw.x - vx, raw.y - vy)
    }

    pub(super) fn logical_point(&self, px: f64, py: f64) -> Point<f32> {
        let scale = f64::from(self.scale_factor);
        Point::new((px / scale) as f32, (py / scale) as f32)
    }

    /// Returns the logical bounding rectangle of the focused editable widget for IME positioning.
    /// Walks up to the nearest semantic ancestor so non-editable buttons, checkboxes, and list
    /// items never spuriously trigger a mobile soft keyboard.
    pub fn ime_cursor_area(&self) -> Option<ironside_core::geometry::Rect<f32>> {
        use ironside_core::semantic::SemanticRole as Role;
        let id = self.runtime.focused_widget()?;
        let mut cur = Some(id);
        let mut role = None;
        while let Some(wid) = cur {
            let Some(w) = self.runtime.get_widget(wid) else {
                break;
            };
            if let Some(sem) = w.semantics() {
                role = Some(sem.role);
                break;
            }
            cur = w.parent();
        }
        let editable = match role {
            Some(Role::TextInput | Role::TextArea | Role::Combobox) => true,
            Some(_) => false,
            None => self
                .runtime
                .widget_tree()
                .is_some_and(|tree| subtree_has_text_edit_cue(tree, id)),
        };
        editable
            .then(|| self.layout.geometry(id).map(|g| g.rect))
            .flatten()
    }

    /// Extends the root widget's background color across safe-area margins (Dynamic Island,
    /// status bar, home indicator) so mobile viewports never show unstyled dark gutters.
    pub(super) fn fill_safe_area_backdrop(&self, scene: &mut ironside_core::scene::RenderScene) {
        if self.safe_area.top <= 0.0
            && self.safe_area.right <= 0.0
            && self.safe_area.bottom <= 0.0
            && self.safe_area.left <= 0.0
        {
            return;
        }
        let Some(root_bg) = self
            .runtime
            .widget_tree()
            .and_then(|tree| tree.get(tree.root_id()))
            .and_then(|root| root.style())
            .and_then(|style| style.background_color)
        else {
            return;
        };
        if root_bg.a == 0 {
            return;
        }
        if let Some(ironside_core::scene::DrawCall::Rectangle {
            rect,
            color,
            corner_radius,
            border,
        }) = scene.draw_calls.first_mut()
            && *color == root_bg
            && *corner_radius == 0.0
            && border.is_none()
        {
            *rect = ironside_core::geometry::Rect::new(
                0.0,
                0.0,
                self.logical_size.width,
                self.logical_size.height,
            );
        }
    }
}

fn subtree_has_text_edit_cue(
    tree: &ironside_core::widget::WidgetTree,
    id: ironside_core::types::WidgetId,
) -> bool {
    let Some(widget) = tree.get(id) else {
        return false;
    };
    if widget.style().is_some_and(|s| {
        s.cursor == Some(ironside_core::style::CursorShape::Text) || s.caret_shape.is_some()
    }) {
        return true;
    }
    widget
        .children()
        .iter()
        .any(|&child| subtree_has_text_edit_cue(tree, child))
}

pub(super) fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}
