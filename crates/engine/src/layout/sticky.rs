//! Native `Position::Sticky` visual & hit-test offset solver shared by `SceneBuilder` and
//! `LayoutTree::hit_test_with_scroll`.

use ironside_core::geometry::Rect;
use ironside_core::style::{LayoutDirection, Position, Style};

/// Tracks the nearest scrollable ancestor viewport and immediate containing block (in layout
/// coordinates) needed to resolve `Position::Sticky` offsets.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct StickyContext {
    pub(crate) scroll_viewport: Option<Rect<f32>>,
    pub(crate) containing_rect: Option<Rect<f32>>,
}

impl StickyContext {
    /// Returns a child context when entering a non-scrollable container with layout `rect`.
    pub(crate) fn with_container(self, rect: Rect<f32>) -> Self {
        Self {
            scroll_viewport: self.scroll_viewport,
            containing_rect: Some(rect),
        }
    }

    /// Returns a child context when entering a scrollable container at layout `rect` with
    /// effective scroll offset `(eff_sx, eff_sy)`.
    pub(crate) fn with_scroll_container(self, rect: Rect<f32>, eff_sx: f32, eff_sy: f32) -> Self {
        Self {
            scroll_viewport: Some(Rect::new(
                rect.x + eff_sx,
                rect.y + eff_sy,
                rect.width,
                rect.height,
            )),
            containing_rect: Some(rect),
        }
    }

    /// Computes the `(dx, dy)` sticky clamping translation in layout coordinates for `node_rect`.
    /// Returns `(0.0, 0.0)` for non-sticky nodes or when not inside a scrollable container.
    pub(crate) fn sticky_delta(
        self,
        node_rect: Rect<f32>,
        style: Option<&Style>,
        direction: LayoutDirection,
    ) -> (f32, f32) {
        let Some(style) = style else {
            return (0.0, 0.0);
        };
        if style.position != Some(Position::Sticky) {
            return (0.0, 0.0);
        }
        let Some(viewport) = self.scroll_viewport else {
            return (0.0, 0.0);
        };
        let Some(inset) = style.resolved_inset(direction) else {
            return (0.0, 0.0);
        };
        let container = self.containing_rect.unwrap_or(viewport);

        let dy = if let Some(top) = inset.top.filter(|v| v.is_finite()) {
            let min_y = viewport.y + top;
            let max_y = (container.y + container.height - node_rect.height).max(node_rect.y);
            node_rect.y.max(min_y).min(max_y) - node_rect.y
        } else if let Some(bottom) = inset.bottom.filter(|v| v.is_finite()) {
            let max_y = viewport.y + viewport.height - bottom - node_rect.height;
            let min_y = container.y.min(node_rect.y);
            node_rect.y.min(max_y).max(min_y) - node_rect.y
        } else {
            0.0
        };

        let dx = if let Some(left) = inset.left.filter(|v| v.is_finite()) {
            let min_x = viewport.x + left;
            let max_x = (container.x + container.width - node_rect.width).max(node_rect.x);
            node_rect.x.max(min_x).min(max_x) - node_rect.x
        } else if let Some(right) = inset.right.filter(|v| v.is_finite()) {
            let max_x = viewport.x + viewport.width - right - node_rect.width;
            let min_x = container.x.min(node_rect.x);
            node_rect.x.min(max_x).max(min_x) - node_rect.x
        } else {
            0.0
        };

        (dx, dy)
    }
}

#[cfg(test)]
mod tests {
    use ironside_core::geometry::{Insets, Rect};
    use ironside_core::style::{LayoutDirection, Position, Style};

    use super::StickyContext;

    #[test]
    fn sticky_top_clamps_to_viewport_and_stops_at_containing_block_bottom() {
        let scroll = Rect::new(0.0, 0.0, 320.0, 200.0);
        let section = Rect::new(0.0, 100.0, 320.0, 200.0);
        let header = Rect::new(0.0, 100.0, 320.0, 40.0);
        let style = Style {
            position: Some(Position::Sticky),
            inset: Some(Insets::new(Some(0.0), None, None, None)),
            ..Style::empty()
        };

        // Before scrolling past section top: no offset.
        let ctx0 = StickyContext::default()
            .with_scroll_container(scroll, 0.0, 50.0)
            .with_container(section);
        assert_eq!(
            ctx0.sticky_delta(header, Some(&style), LayoutDirection::Ltr),
            (0.0, 0.0)
        );

        // Scrolled to y=180: header pins at viewport top (y=180 => dy=+80).
        let ctx1 = StickyContext::default()
            .with_scroll_container(scroll, 0.0, 180.0)
            .with_container(section);
        assert_eq!(
            ctx1.sticky_delta(header, Some(&style), LayoutDirection::Ltr),
            (0.0, 80.0)
        );

        // Scrolled to y=280: section bottom is 300, header height 40 => max_y = 260 (dy=+160).
        let ctx2 = StickyContext::default()
            .with_scroll_container(scroll, 0.0, 280.0)
            .with_container(section);
        assert_eq!(
            ctx2.sticky_delta(header, Some(&style), LayoutDirection::Ltr),
            (0.0, 160.0)
        );
    }

    #[test]
    fn sticky_left_pins_frozen_column_horizontally() {
        let scroll = Rect::new(0.0, 0.0, 300.0, 200.0);
        let row = Rect::new(0.0, 0.0, 800.0, 40.0);
        let cell = Rect::new(0.0, 0.0, 80.0, 40.0);
        let style = Style {
            position: Some(Position::Sticky),
            inset: Some(Insets::new(None, None, None, Some(10.0))),
            ..Style::empty()
        };
        let ctx = StickyContext::default()
            .with_scroll_container(scroll, 120.0, 0.0)
            .with_container(row);
        assert_eq!(
            ctx.sticky_delta(cell, Some(&style), LayoutDirection::Ltr),
            (130.0, 0.0)
        );
    }
}
