use std::borrow::Cow;
use std::sync::Arc;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{Clip, DrawCall, RenderScene};
use ironside_core::style::{Border, Color, Overflow, Style, WidgetInteractionState};
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use crate::runtime::Runtime;

use super::text::DEFAULT_FONT_SIZE;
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
        let mut scene = RenderScene::new();
        let mut ctx = BuildCtx {
            tree,
            layout,
            state_for: &state_for,
            scene: &mut scene,
        };
        ctx.visit(tree.root());
        scene
    }

    /// Convenience helper building a `RenderScene` with interaction flags queried from `runtime`.
    pub fn build_for_runtime(runtime: &Runtime, layout: &LayoutTree) -> Option<RenderScene> {
        let tree = runtime.widget_tree()?;
        Some(Self::build_with_state(tree, layout, |id| {
            runtime.widget_state(id)
        }))
    }
}

struct BuildCtx<'a, F: Fn(WidgetId) -> WidgetInteractionState> {
    tree: &'a WidgetTree,
    layout: &'a LayoutTree,
    state_for: &'a F,
    scene: &'a mut RenderScene,
}

impl<F: Fn(WidgetId) -> WidgetInteractionState> BuildCtx<'_, F> {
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

    fn visit(&mut self, widget: &Widget) {
        match widget.kind() {
            WidgetKind::Empty => {}
            WidgetKind::Component => {
                self.visit_children(widget);
            }
            WidgetKind::Container => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                emit_rect_if_visible(self.scene, geom.rect, style);

                if style.and_then(|s| s.overflow) == Some(Overflow::Clip) {
                    let len_before = self.scene.draw_calls.len();
                    self.scene.add_draw_call(DrawCall::PushClip(Clip {
                        rect: geom.rect,
                        corner_radius: sanitize_corner_radius(style),
                    }));
                    self.visit_children(widget);
                    if self.scene.draw_calls.len() == len_before + 1 {
                        self.scene.draw_calls.pop();
                    } else {
                        self.scene.add_draw_call(DrawCall::PopClip);
                    }
                } else {
                    self.visit_children(widget);
                }
            }
            WidgetKind::Text(text) => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                emit_rect_if_visible(self.scene, geom.rect, style);
                if !text.is_empty() {
                    let color = style.and_then(|s| s.color).unwrap_or(Color::black());
                    let font_size = sanitize_font_size(style);
                    let padding = style.and_then(|s| s.padding);
                    let position = Point::new(
                        geom.rect.x + padding.map_or(0.0, |p| p.left),
                        geom.rect.y + padding.map_or(0.0, |p| p.top),
                    );
                    self.scene.add_draw_call(DrawCall::Text {
                        position,
                        text: text.clone(),
                        color,
                        font_size,
                    });
                }
            }
            WidgetKind::Placeholder { .. } => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let resolved = self.effective_style(widget);
                emit_rect_if_visible(self.scene, geom.rect, resolved.as_deref());
            }
            WidgetKind::Image { image_id, .. } => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let resolved = self.effective_style(widget);
                emit_rect_if_visible(self.scene, geom.rect, resolved.as_deref());
                self.scene.add_draw_call(DrawCall::Image {
                    rect: geom.rect,
                    image_id: *image_id,
                });
            }
            WidgetKind::VectorGraphic(data) => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                let resolved = self.effective_style(widget);
                let style = resolved.as_deref();
                emit_rect_if_visible(self.scene, geom.rect, style);
                self.scene.add_draw_call(DrawCall::VectorGraphic {
                    rect: geom.rect,
                    data: Arc::clone(data),
                    current_color: style.and_then(|s| s.color).unwrap_or(Color::black()),
                });
            }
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
