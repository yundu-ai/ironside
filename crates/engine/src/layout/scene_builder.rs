use std::borrow::Cow;
use std::sync::Arc;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{Clip, DrawCall, RenderScene};
use ironside_core::style::{Border, Color, Overflow, Style, TextOverflow, WidgetInteractionState};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use crate::runtime::{OverlayEntry, Runtime};

use super::text::{DEFAULT_FONT_SIZE, MonospaceTextMeasurer, TextMeasurer, truncate_with_ellipsis};
use super::tree::LayoutTree;

/// Translates a `WidgetTree` and computed `LayoutTree` into a backend-agnostic `RenderScene`.
pub struct SceneBuilder;

impl SceneBuilder {
    pub fn build(tree: &WidgetTree, layout: &LayoutTree) -> RenderScene {
        Self::build_with_state(tree, layout, |_| WidgetInteractionState::default())
    }

    /// Builds a `RenderScene` resolving each widget's `StateStyle` against `state_for(widget_id)`.
    pub fn build_with_state(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
    ) -> RenderScene {
        Self::build_with_state_and_scroll(tree, layout, state_for, |_| (0.0, 0.0))
    }

    /// Builds a `RenderScene` resolving both `StateStyle` and scroll container offsets, plus any
    /// overlays discovered in `layout`.
    pub fn build_with_state_and_scroll(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
    ) -> RenderScene {
        let overlay_ids: Vec<WidgetId> = layout.overlay_roots.iter().map(|o| o.widget_id).collect();
        Self::build_with_state_scroll_and_overlay_ids(
            tree,
            layout,
            state_for,
            scroll_for,
            &overlay_ids,
        )
    }

    /// Builds a `RenderScene` outputting the main tree followed by overlays in stack order.
    pub fn build_with_state_scroll_and_overlays(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
        overlays: &[OverlayEntry],
    ) -> RenderScene {
        let overlay_ids: Vec<WidgetId> = overlays.iter().map(|o| o.widget_id).collect();
        Self::build_with_state_scroll_and_overlay_ids(
            tree,
            layout,
            state_for,
            scroll_for,
            &overlay_ids,
        )
    }

    fn build_with_state_scroll_and_overlay_ids(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
        overlay_ids: &[WidgetId],
    ) -> RenderScene {
        let mut scene = RenderScene::new();
        let mut ctx = BuildCtx {
            tree,
            layout,
            state_for: &state_for,
            scroll_for: &scroll_for,
            scroll_offset: (0.0, 0.0),
            scene: &mut scene,
        };
        ctx.visit(tree.root());

        let viewport_rect = layout
            .geometry(tree.root_id())
            .map(|g| g.rect)
            .unwrap_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0));
        for &overlay_id in overlay_ids {
            if let Some(overlay_widget) = tree.get(overlay_id) {
                ctx.visit_overlay_root(overlay_widget, viewport_rect);
            }
        }
        scene
    }

    /// Convenience helper building a `RenderScene` with interaction flags, scroll offsets, and
    /// overlay stack order from `runtime`.
    pub fn build_for_runtime(runtime: &Runtime, layout: &LayoutTree) -> Option<RenderScene> {
        let tree = runtime.widget_tree()?;
        Some(Self::build_with_state_scroll_and_overlays(
            tree,
            layout,
            |id| runtime.widget_state(id),
            |id| {
                let off = runtime.scroll_offset(id);
                (off.x, off.y)
            },
            runtime.overlay_stack(),
        ))
    }
}

struct BuildCtx<'a, F: Fn(WidgetId) -> WidgetInteractionState, S: Fn(WidgetId) -> (f32, f32)> {
    tree: &'a WidgetTree,
    layout: &'a LayoutTree,
    state_for: &'a F,
    scroll_for: &'a S,
    scroll_offset: (f32, f32),
    scene: &'a mut RenderScene,
}

impl<F: Fn(WidgetId) -> WidgetInteractionState, S: Fn(WidgetId) -> (f32, f32)> BuildCtx<'_, F, S> {
    fn shifted_rect(&self, rect: Rect<f32>) -> Rect<f32> {
        Rect::new(
            rect.x - self.scroll_offset.0,
            rect.y - self.scroll_offset.1,
            rect.width,
            rect.height,
        )
    }

    fn effective_style<'w>(&self, widget: &'w Widget) -> Option<Cow<'w, Style>> {
        let style = widget.style()?;
        if style.states.is_some() {
            Some(Cow::Owned(
                style.resolve_for_state((self.state_for)(widget.id())),
            ))
        } else {
            Some(Cow::Borrowed(style))
        }
    }

    fn visit_overlay_root(&mut self, widget: &Widget, viewport_rect: Rect<f32>) {
        let WidgetKind::Overlay(spec) = widget.kind() else {
            return;
        };
        if let Some(backdrop) = spec.backdrop
            && backdrop.a > 0
            && viewport_rect.width > 0.0
            && viewport_rect.height > 0.0
        {
            self.scene.add_draw_call(DrawCall::Rectangle {
                rect: viewport_rect,
                color: backdrop,
                corner_radius: 0.0,
                border: None,
            });
        }
        let prev_offset = self.scroll_offset;
        self.scroll_offset = (0.0, 0.0);
        if let Some(geom) = self.layout.geometry(widget.id()) {
            let resolved = self.effective_style(widget);
            emit_rect_if_visible(self.scene, geom.rect, resolved.as_deref());
        }
        self.visit_children(widget);
        self.scroll_offset = prev_offset;
    }

    fn visit(&mut self, widget: &Widget) {
        match widget.kind() {
            WidgetKind::Empty | WidgetKind::Overlay(_) => {}
            WidgetKind::Component => {
                self.visit_children(widget);
            }
            WidgetKind::Container => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let rect = self.shifted_rect(geom.rect);
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                emit_rect_if_visible(self.scene, rect, style);

                let overflow = style.and_then(|s| s.overflow).unwrap_or_default();
                if overflow.clips_children() {
                    let len_before = self.scene.draw_calls.len();
                    self.scene.add_draw_call(DrawCall::PushClip(Clip {
                        rect,
                        corner_radius: sanitize_corner_radius(style),
                    }));
                    let prev_offset = self.scroll_offset;
                    if overflow.is_scrollable() {
                        let (sx, sy) = (self.scroll_for)(widget.id());
                        self.scroll_offset = (prev_offset.0 + sx, prev_offset.1 + sy);
                    }
                    self.visit_children(widget);
                    self.scroll_offset = prev_offset;
                    if self.scene.draw_calls.len() == len_before + 1 {
                        self.scene.draw_calls.pop();
                    } else {
                        self.scene.add_draw_call(DrawCall::PopClip);
                    }
                    if overflow.is_scrollable() {
                        self.emit_scrollbar_if_needed(widget.id(), rect, overflow);
                    }
                } else {
                    self.visit_children(widget);
                }
            }
            WidgetKind::RichText(spans) => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let rect = self.shifted_rect(geom.rect);
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                emit_rect_if_visible(self.scene, rect, style);

                let base_color = style.and_then(|s| s.color).unwrap_or(Color::black());
                let base_font_size = sanitize_font_size(style);
                let padding = style.and_then(|s| s.padding);
                let mut cursor_x = rect.x + padding.map_or(0.0, |p| p.left);
                let text_y = rect.y + padding.map_or(0.0, |p| p.top);
                let measurer = MonospaceTextMeasurer::default();

                for span in spans {
                    if span.text.is_empty() {
                        continue;
                    }
                    let font_size = span
                        .style
                        .font_size
                        .filter(|s| s.is_finite() && *s > 0.0)
                        .unwrap_or(base_font_size);
                    let color = span.style.color.unwrap_or(base_color);
                    let mut span_style = Style {
                        font_size: Some(font_size),
                        ..Style::default()
                    };
                    if span.style.monospace {
                        span_style.font_family = Some("monospace".to_string());
                    }
                    let span_size = measurer.measure(&span.text, Some(&span_style), None);
                    let bold_factor = if span.style.bold { 1.05 } else { 1.0 };
                    let advance = span_size.width * bold_factor;

                    if let Some(bg) = span.style.background_color
                        && bg.a > 0
                    {
                        self.scene.add_draw_call(DrawCall::Rectangle {
                            rect: Rect::new(cursor_x, text_y, advance, span_size.height),
                            color: bg,
                            corner_radius: 2.0,
                            border: None,
                        });
                    }
                    self.scene.add_draw_call(DrawCall::Text {
                        text: span.text.clone(),
                        position: Point::new(cursor_x, text_y),
                        color,
                        font_size,
                    });
                    cursor_x += advance;
                }
            }
            WidgetKind::Text(text) => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let rect = self.shifted_rect(geom.rect);
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                emit_rect_if_visible(self.scene, rect, style);
                if !text.is_empty() {
                    let color = style.and_then(|s| s.color).unwrap_or(Color::black());
                    let font_size = sanitize_font_size(style);
                    let padding = style.and_then(|s| s.padding);
                    let inner_w = (rect.width - padding.map_or(0.0, |p| p.left + p.right)).max(0.0);
                    let rendered_text =
                        if style.and_then(|s| s.text_overflow) == Some(TextOverflow::Ellipsis) {
                            let spacing = style.and_then(|s| s.letter_spacing).unwrap_or(0.0);
                            let measurer = MonospaceTextMeasurer::default();
                            truncate_with_ellipsis(text, inner_w, font_size, spacing, &measurer)
                        } else {
                            text.clone()
                        };
                    let position = Point::new(
                        rect.x + padding.map_or(0.0, |p| p.left),
                        rect.y + padding.map_or(0.0, |p| p.top),
                    );
                    self.scene.add_draw_call(DrawCall::Text {
                        position,
                        text: rendered_text,
                        color,
                        font_size,
                    });
                }
            }
            WidgetKind::Placeholder { .. } => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let rect = self.shifted_rect(geom.rect);
                let resolved = self.effective_style(widget);
                emit_rect_if_visible(self.scene, rect, resolved.as_deref());
            }
            WidgetKind::Image { image_id, .. } => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let rect = self.shifted_rect(geom.rect);
                let resolved = self.effective_style(widget);
                emit_rect_if_visible(self.scene, rect, resolved.as_deref());
                self.scene.add_draw_call(DrawCall::Image {
                    rect,
                    image_id: *image_id,
                });
            }
            WidgetKind::VectorGraphic(data) => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let rect = self.shifted_rect(geom.rect);
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                emit_rect_if_visible(self.scene, rect, style);
                self.scene.add_draw_call(DrawCall::VectorGraphic {
                    rect,
                    data: Arc::clone(data),
                    current_color: style.and_then(|s| s.color).unwrap_or(Color::black()),
                });
            }
        }
    }

    fn emit_scrollbar_if_needed(&mut self, id: WidgetId, rect: Rect<f32>, overflow: Overflow) {
        let Some((_, content_h)) =
            crate::runtime::scroll::content_extent(self.tree, self.layout, id)
        else {
            return;
        };
        if rect.height <= 0.0 || rect.width < 6.0 {
            return;
        }
        let overflows = content_h > rect.height + 0.5;
        if !overflows && overflow != Overflow::Scroll {
            return;
        }
        let bar_w = 6.0_f32.min(rect.width * 0.25);
        let track_x = rect.x + rect.width - bar_w;
        self.scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(track_x, rect.y, bar_w, rect.height),
            color: Color::rgba(120, 130, 145, 50),
            corner_radius: bar_w * 0.5,
            border: None,
        });
        if overflows {
            let ratio = (rect.height / content_h).clamp(0.1, 1.0);
            let thumb_h = (rect.height * ratio).max(12.0).min(rect.height);
            let max_scroll = (content_h - rect.height).max(1.0);
            let (_, sy) = (self.scroll_for)(id);
            let thumb_y = rect.y + (sy / max_scroll).clamp(0.0, 1.0) * (rect.height - thumb_h);
            self.scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(track_x, thumb_y, bar_w, thumb_h),
                color: Color::rgba(160, 170, 185, 160),
                corner_radius: bar_w * 0.5,
                border: None,
            });
        }
    }

    fn visit_children(&mut self, widget: &Widget) {
        for &child_id in widget.children() {
            if let Some(child) = self.tree.get(child_id) {
                self.visit(child);
            }
        }
    }
}

fn sanitize_corner_radius(style: Option<&Style>) -> f32 {
    style
        .and_then(|s| s.corner_radii.map(|r| r.max_radius()).or(s.corner_radius))
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(0.0)
}

fn sanitize_font_size(style: Option<&Style>) -> f32 {
    style
        .and_then(|s| s.font_size)
        .filter(|fs| fs.is_finite() && *fs > 0.0)
        .unwrap_or(DEFAULT_FONT_SIZE)
}

fn visible_border(style: &Style) -> Option<Border> {
    style
        .border
        .filter(|b| b.width.is_finite() && b.width > 0.0 && b.color.a > 0)
}

fn emit_rect_if_visible(scene: &mut RenderScene, rect: Rect<f32>, style: Option<&Style>) {
    let Some(style) = style else {
        return;
    };
    let corner_radius = sanitize_corner_radius(Some(style));

    if let Some(shadow) = style.box_shadow
        && shadow.color.a > 0
    {
        scene.add_draw_call(DrawCall::BoxShadow {
            rect,
            shadow,
            corner_radius,
        });
    }

    if let Some(gradient) = style.background_gradient {
        scene.add_draw_call(DrawCall::GradientRect {
            rect,
            gradient,
            corner_radius,
        });
    }

    let bg = style.background_color.filter(|c| c.a > 0);
    let border = visible_border(style);
    if bg.is_some() || border.is_some() {
        scene.add_draw_call(DrawCall::Rectangle {
            rect,
            color: bg.unwrap_or(Color::transparent()),
            corner_radius,
            border,
        });
    }

    if let Some(sides) = style.border_sides {
        if let Some(b) = sides.top.filter(|b| b.width > 0.0 && b.color.a > 0) {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(rect.x, rect.y, rect.width, b.width),
                color: b.color,
                corner_radius: 0.0,
                border: None,
            });
        }
        if let Some(b) = sides.bottom.filter(|b| b.width > 0.0 && b.color.a > 0) {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(rect.x, rect.y + rect.height - b.width, rect.width, b.width),
                color: b.color,
                corner_radius: 0.0,
                border: None,
            });
        }
        if let Some(b) = sides.left.filter(|b| b.width > 0.0 && b.color.a > 0) {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(rect.x, rect.y, b.width, rect.height),
                color: b.color,
                corner_radius: 0.0,
                border: None,
            });
        }
        if let Some(b) = sides.right.filter(|b| b.width > 0.0 && b.color.a > 0) {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(rect.x + rect.width - b.width, rect.y, b.width, rect.height),
                color: b.color,
                corner_radius: 0.0,
                border: None,
            });
        }
    }
}
