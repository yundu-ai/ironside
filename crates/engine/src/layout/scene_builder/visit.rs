use std::borrow::Cow;
use std::sync::Arc;

use ironside_core::geometry::{Point, Rect, Transform};
use ironside_core::scene::{Clip, DrawCall, RenderScene};
use ironside_core::style::{Color, LayoutDirection, Style, TextOverflow, WidgetInteractionState};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use crate::runtime::Runtime;

use super::super::hit_test::children_ordered_by_z;
use super::super::sticky::StickyContext;
use super::super::text::{TextMeasurer, truncate_with_ellipsis};
use super::super::tree::LayoutTree;
use super::helpers::{
    active_clip_intersection, compose_transforms, emit_rect_if_visible, emit_rich_text,
    plan_container_layer, record_caret_if_present, resolve_scene_text_style,
    resolve_text_modifiers, sanitize_corner_radius, sanitize_font_size, text_align_offset_x,
};
use super::scrollbars::emit_scrollbars_if_needed;

struct LeafDraw<'w> {
    rect: Rect<f32>,
    style: Option<Cow<'w, Style>>,
    direction: LayoutDirection,
    opacity: f32,
    transform: Transform,
}

pub(super) struct BuildCtx<
    'a,
    F: Fn(WidgetId) -> WidgetInteractionState,
    S: Fn(WidgetId) -> (f32, f32),
> {
    pub(super) tree: &'a WidgetTree,
    pub(super) layout: &'a LayoutTree,
    pub(super) state_for: &'a F,
    pub(super) scroll_for: &'a S,
    pub(super) runtime: Option<&'a Runtime>,
    pub(super) measurer: &'a dyn TextMeasurer,
    pub(super) is_cell_grid: bool,
    pub(super) scroll_offset: (f32, f32),
    pub(super) sticky: StickyContext,
    pub(super) opacity: f32,
    pub(super) transform: Transform,
    pub(super) clip_stack: Vec<Rect<f32>>,
    pub(super) scene: &'a mut RenderScene,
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
        let mut resolved = if style.states.is_some() {
            Cow::Owned(style.resolve_for_state((self.state_for)(widget.id())))
        } else {
            Cow::Borrowed(style)
        };
        if let Some(rt) = self.runtime {
            if let Some(animated_bg) = rt.sample_color_transition(widget.id(), "background_color") {
                resolved.to_mut().background_color = Some(animated_bg);
            }
            if let Some(animated_opacity) = rt.sample_scalar_transition(widget.id(), "opacity") {
                resolved.to_mut().opacity = Some(animated_opacity.clamp(0.0, 1.0));
            }
            if let Some(animated_transform) =
                rt.sample_transform_transition(widget.id(), "transform")
            {
                resolved.to_mut().transform = Some(animated_transform);
            }
        }
        Some(resolved)
    }

    fn effective_opacity(&self, style: Option<&Style>) -> f32 {
        let local = style
            .and_then(|s| s.opacity)
            .filter(|v| v.is_finite())
            .map_or(1.0, |v| v.clamp(0.0, 1.0));
        (self.opacity * local).clamp(0.0, 1.0)
    }

    fn effective_transform(&self, widget_id: WidgetId, style: Option<&Style>) -> Transform {
        let local = style.and_then(|s| s.transform).or_else(|| {
            self.runtime
                .and_then(|rt| rt.sample_transform_transition(widget_id, "transform"))
        });
        match local {
            Some(local) if local != Transform::identity() => {
                compose_transforms(self.transform, local)
            }
            _ => self.transform,
        }
    }

    pub(super) fn visit_overlay_root(&mut self, widget: &Widget, viewport_rect: Rect<f32>) {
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
        let prev_opacity = self.opacity;
        let prev_transform = self.transform;
        self.scroll_offset = (0.0, 0.0);
        self.opacity = 1.0;
        self.transform = Transform::identity();
        if let Some(geom) = self.layout.geometry(widget.id()) {
            let resolved = self.effective_style(widget);
            let style = resolved.as_deref();
            let direction = self.layout.resolved_direction(widget.id());
            self.opacity = self.effective_opacity(style);
            self.transform = self.effective_transform(widget.id(), style);
            emit_rect_if_visible(
                self.scene,
                geom.rect,
                style,
                direction,
                self.opacity,
                self.transform,
            );
            record_caret_if_present(self.scene, geom.rect, style, &self.clip_stack);
        }
        self.visit_children(widget);
        self.scroll_offset = prev_offset;
        self.opacity = prev_opacity;
        self.transform = prev_transform;
    }

    pub(super) fn visit(&mut self, widget: &Widget) {
        match widget.kind() {
            WidgetKind::Empty | WidgetKind::Overlay(_) => {}
            WidgetKind::Component => {
                self.visit_children(widget);
            }
            WidgetKind::Container => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                let direction = self.layout.resolved_direction(widget.id());
                let (sticky_dx, sticky_dy) = self.sticky.sticky_delta(geom.rect, style, direction);
                let prev_node_offset = self.scroll_offset;
                self.scroll_offset = (
                    prev_node_offset.0 - sticky_dx,
                    prev_node_offset.1 - sticky_dy,
                );
                let rect = self.shifted_rect(geom.rect);
                let mut plan = plan_container_layer(self.opacity, style, widget.children().len());
                let a11y_prefs = self
                    .runtime
                    .map(Runtime::accessibility_preferences)
                    .unwrap_or_default();
                let mut adjusted_style: Option<Style> = None;
                if a11y_prefs.should_disable_blur() && plan.backdrop_blur > 0.0 {
                    plan.backdrop_blur = 0.0;
                    plan.push_layer = plan.layer_opacity < 1.0 - 1e-4;
                    if let Some(s) = style {
                        let mut solid = s.clone();
                        solid.backdrop_blur = None;
                        if let Some(bg) = solid.background_color
                            && bg.a > 0
                            && bg.a < 255
                        {
                            solid.background_color = Some(Color::rgba(bg.r, bg.g, bg.b, 255));
                        }
                        adjusted_style = Some(solid);
                    }
                }
                if a11y_prefs.is_high_contrast_active() && (self.state_for)(widget.id()).focused {
                    let mut hc = adjusted_style
                        .take()
                        .or_else(|| style.cloned())
                        .unwrap_or_else(Style::empty);
                    let min_ring = a11y_prefs.focus_ring_width();
                    let border_color = hc
                        .border
                        .map(|b| b.color)
                        .unwrap_or(Color::rgb(255, 230, 0));
                    let width = hc.border.map_or(min_ring, |b| b.width.max(min_ring));
                    hc.border = Some(ironside_core::style::Border {
                        width,
                        color: border_color,
                        style: ironside_core::style::BorderStyle::Solid,
                    });
                    adjusted_style = Some(hc);
                }
                let style = adjusted_style.as_ref().or(style);
                let next_transform = self.effective_transform(widget.id(), style);
                if plan.push_layer {
                    let layer_idx = self.scene.add_draw_call(DrawCall::PushLayer {
                        rect,
                        opacity: plan.layer_opacity,
                        backdrop_blur: plan.backdrop_blur,
                        corner_radius: sanitize_corner_radius(style),
                    });
                    if let Some(radii) = style.and_then(|s| s.corner_radii) {
                        self.scene.set_corner_radii(layer_idx, radii);
                    }
                    self.scene.set_draw_transform(layer_idx, next_transform);
                }
                emit_rect_if_visible(
                    self.scene,
                    rect,
                    style,
                    direction,
                    plan.inner_opacity,
                    next_transform,
                );
                record_caret_if_present(self.scene, rect, style, &self.clip_stack);

                let prev_opacity = self.opacity;
                let prev_transform = self.transform;
                self.opacity = plan.inner_opacity;
                self.transform = next_transform;

                let overflow_x = style.map(Style::effective_overflow_x).unwrap_or_default();
                let overflow_y = style.map(Style::effective_overflow_y).unwrap_or_default();
                let clips_children = overflow_x.clips_children() || overflow_y.clips_children();
                let is_scrollable = overflow_x.is_scrollable() || overflow_y.is_scrollable();
                if clips_children {
                    let len_before = self.scene.draw_calls.len();
                    let clip_idx = self.scene.add_draw_call(DrawCall::PushClip(Clip {
                        rect,
                        corner_radius: sanitize_corner_radius(style),
                    }));
                    if let Some(radii) = style.and_then(|s| s.corner_radii) {
                        self.scene.set_corner_radii(clip_idx, radii);
                    }
                    self.clip_stack.push(rect);
                    let prev_offset = self.scroll_offset;
                    let prev_sticky = self.sticky;
                    let (mut eff_sx, mut eff_sy) = (0.0, 0.0);
                    if is_scrollable {
                        let (sx, sy) = (self.scroll_for)(widget.id());
                        if sx != 0.0 || sy != 0.0 {
                            let (max_x, max_y) = crate::runtime::scroll::max_scroll_bounds(
                                self.tree,
                                self.layout,
                                widget.id(),
                            )
                            .unwrap_or((f32::INFINITY, f32::INFINITY));
                            eff_sx = if overflow_x.is_scrollable() {
                                sx.clamp(0.0, max_x)
                            } else {
                                0.0
                            };
                            eff_sy = if overflow_y.is_scrollable() {
                                sy.clamp(0.0, max_y)
                            } else {
                                0.0
                            };
                        }
                        self.scroll_offset = (prev_offset.0 + eff_sx, prev_offset.1 + eff_sy);
                        self.sticky = prev_sticky.with_scroll_container(geom.rect, eff_sx, eff_sy);
                    } else {
                        self.sticky = prev_sticky.with_container(geom.rect);
                    }
                    self.visit_children(widget);
                    self.sticky = prev_sticky;
                    self.scroll_offset = prev_offset;
                    self.clip_stack.pop();
                    if self.scene.draw_calls.len() == len_before + 1 {
                        self.scene.pop_draw_call();
                    } else {
                        self.scene.add_draw_call(DrawCall::PopClip);
                    }
                    if is_scrollable {
                        emit_scrollbars_if_needed(
                            self.scene,
                            self.tree,
                            self.layout,
                            widget.id(),
                            rect,
                            overflow_x,
                            overflow_y,
                            (self.scroll_for)(widget.id()),
                            self.is_cell_grid,
                            direction.is_rtl(),
                        );
                    }
                } else {
                    let prev_sticky = self.sticky;
                    self.sticky = prev_sticky.with_container(geom.rect);
                    self.visit_children(widget);
                    self.sticky = prev_sticky;
                }

                if plan.push_layer {
                    self.scene.add_draw_call(DrawCall::PopLayer);
                }

                self.scroll_offset = prev_node_offset;
                self.opacity = prev_opacity;
                self.transform = prev_transform;
            }
            WidgetKind::RichText(spans) => {
                if let Some(leaf) = self.prepare_leaf(widget) {
                    let style = leaf.style.as_deref();
                    record_caret_if_present(self.scene, leaf.rect, style, &self.clip_stack);
                    let font_scale = self
                        .runtime
                        .map(|rt| rt.accessibility_preferences().clamped_font_scale())
                        .unwrap_or(1.0);
                    emit_rich_text(
                        self.scene,
                        spans,
                        leaf.rect,
                        style,
                        leaf.direction,
                        font_scale,
                        leaf.opacity,
                        leaf.transform,
                    );
                }
            }
            WidgetKind::Text(text) => {
                let Some(leaf) = self.prepare_leaf(widget) else {
                    return;
                };
                let style = leaf.style.as_deref();
                record_caret_if_present(self.scene, leaf.rect, style, &self.clip_stack);
                if !text.is_empty() && leaf.opacity > 0.0 {
                    let color = style.and_then(|s| s.color).unwrap_or(Color::black());
                    let font_scale = self
                        .runtime
                        .map(|rt| rt.accessibility_preferences().clamped_font_scale())
                        .unwrap_or(1.0);
                    let font_size = sanitize_font_size(style) * font_scale;
                    let modifiers = resolve_text_modifiers(style);
                    let padding = style.and_then(|s| s.resolved_padding(leaf.direction));
                    let inner_w =
                        (leaf.rect.width - padding.map_or(0.0, |p| p.left + p.right)).max(0.0);
                    let text_style = resolve_scene_text_style(style, Some(inner_w), leaf.direction);
                    let rendered_text =
                        if style.and_then(|s| s.text_overflow) == Some(TextOverflow::Ellipsis) {
                            let spacing = style.and_then(|s| s.letter_spacing).unwrap_or(0.0);
                            truncate_with_ellipsis(text, inner_w, font_size, spacing, self.measurer)
                        } else {
                            text.clone()
                        };
                    let align_offset_x = text_align_offset_x(
                        &rendered_text,
                        inner_w,
                        style,
                        leaf.direction,
                        self.measurer,
                    );
                    let position = Point::new(
                        leaf.rect.x + padding.map_or(0.0, |p| p.left) + align_offset_x,
                        leaf.rect.y + padding.map_or(0.0, |p| p.top),
                    );
                    let idx = self.scene.add_rich_styled_text(
                        position,
                        rendered_text,
                        color,
                        font_size,
                        modifiers,
                        text_style,
                    );
                    self.apply_leaf_draw(idx, &leaf);
                }
            }
            WidgetKind::Placeholder { .. } => {
                if let Some(leaf) = self.prepare_leaf(widget) {
                    record_caret_if_present(
                        self.scene,
                        leaf.rect,
                        leaf.style.as_deref(),
                        &self.clip_stack,
                    );
                }
            }
            WidgetKind::Image { image_id, alt_text } => {
                if let Some(leaf) = self.prepare_leaf(widget)
                    && leaf.opacity > 0.0
                {
                    let idx = self.scene.add_draw_call(DrawCall::Image {
                        rect: leaf.rect,
                        image_id: *image_id,
                        alt_text: alt_text.clone(),
                    });
                    self.apply_leaf_draw(idx, &leaf);
                }
            }
            WidgetKind::VectorGraphic(data) => {
                if let Some(leaf) = self.prepare_leaf(widget)
                    && leaf.opacity > 0.0
                {
                    let style = leaf.style.as_deref();
                    let current_color = style.and_then(|s| s.color).unwrap_or(Color::black());
                    let idx = self.scene.add_draw_call(DrawCall::VectorGraphic {
                        rect: leaf.rect,
                        data: Arc::clone(data),
                        current_color,
                    });
                    let should_flip = leaf.direction.is_rtl()
                        && style.and_then(|s| s.auto_flip_rtl) == Some(true);
                    if should_flip {
                        self.scene.set_auto_flip_rtl(idx, true);
                        let mirrored = compose_transforms(
                            leaf.transform,
                            Transform::flip_horizontal_in_rect(leaf.rect),
                        );
                        self.scene.set_opacity(idx, leaf.opacity);
                        self.scene.set_draw_transform(idx, mirrored);
                    } else {
                        self.apply_leaf_draw(idx, &leaf);
                    }
                }
            }
        }
    }

    #[inline]
    fn apply_leaf_draw(&mut self, idx: usize, leaf: &LeafDraw<'_>) {
        if leaf.opacity < 1.0 - f32::EPSILON {
            self.scene.set_opacity(idx, leaf.opacity);
        }
        if leaf.transform != Transform::identity() {
            self.scene.set_draw_transform(idx, leaf.transform);
        }
    }

    fn prepare_leaf<'w>(&mut self, widget: &'w Widget) -> Option<LeafDraw<'w>> {
        let geom = self.layout.geometry(widget.id())?;
        let rect = self.shifted_rect(geom.rect);
        let style = self.effective_style(widget);
        let style_ref = style.as_deref();
        let direction = self.layout.resolved_direction(widget.id());
        let opacity = self.effective_opacity(style_ref);
        let transform = self.effective_transform(widget.id(), style_ref);
        emit_rect_if_visible(self.scene, rect, style_ref, direction, opacity, transform);
        Some(LeafDraw {
            rect,
            style,
            direction,
            opacity,
            transform,
        })
    }

    fn visit_children(&mut self, widget: &Widget) {
        let cull_clip = (self.transform == Transform::identity())
            .then(|| active_clip_intersection(&self.clip_stack))
            .flatten();
        for &child_id in children_ordered_by_z(self.tree, widget.children()).iter() {
            let Some(child) = self.tree.get(child_id) else {
                continue;
            };
            let is_sticky = self.sticky.scroll_viewport.is_some()
                && child
                    .style()
                    .is_some_and(|s| s.position == Some(ironside_core::style::Position::Sticky));
            if !is_sticky
                && let Some(clip) = cull_clip
                && let Some(entry) = self.layout.computed.get(&child_id)
                && let Some(bounds) = entry.subtree_bounds
            {
                let min_x = bounds.min_x - self.scroll_offset.0;
                let max_x = bounds.max_x - self.scroll_offset.0;
                let min_y = bounds.min_y - self.scroll_offset.1;
                let max_y = bounds.max_y - self.scroll_offset.1;
                if max_x <= clip.x
                    || min_x >= clip.x + clip.width
                    || max_y <= clip.y
                    || min_y >= clip.y + clip.height
                {
                    continue;
                }
            }
            self.visit(child);
        }
    }
}
