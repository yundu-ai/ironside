use std::sync::Arc;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{Clip, DrawCall, RenderScene};
use ironside_core::style::{Border, Color, Overflow, Style};
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use super::text::DEFAULT_FONT_SIZE;
use super::tree::LayoutTree;

/// Translates a `WidgetTree` and computed `LayoutTree` into a backend-agnostic `RenderScene`.
pub struct SceneBuilder;

impl SceneBuilder {
    pub fn build(tree: &WidgetTree, layout: &LayoutTree) -> RenderScene {
        let mut scene = RenderScene::new();
        let mut ctx = BuildCtx {
            tree,
            layout,
            scene: &mut scene,
        };
        ctx.visit(tree.root());
        scene
    }
}

struct BuildCtx<'a> {
    tree: &'a WidgetTree,
    layout: &'a LayoutTree,
    scene: &'a mut RenderScene,
}

impl BuildCtx<'_> {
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
                let style = widget.style();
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
                let style = widget.style();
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
                emit_rect_if_visible(self.scene, geom.rect, widget.style());
            }
            WidgetKind::Image { image_id, .. } => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                emit_rect_if_visible(self.scene, geom.rect, widget.style());
                self.scene.add_draw_call(DrawCall::Image {
                    rect: geom.rect,
                    image_id: *image_id,
                });
            }
            WidgetKind::VectorGraphic(data) => {
                let Some(geom) = self.layout.geometry(widget.id()) else {
                    return;
                };
                emit_rect_if_visible(self.scene, geom.rect, widget.style());
                self.scene.add_draw_call(DrawCall::VectorGraphic {
                    rect: geom.rect,
                    data: Arc::clone(data),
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
        .and_then(|s| s.corner_radius)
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
    let bg = style.background_color.filter(|c| c.a > 0);
    let border = visible_border(style);
    if bg.is_some() || border.is_some() {
        scene.add_draw_call(DrawCall::Rectangle {
            rect,
            color: bg.unwrap_or(Color::transparent()),
            corner_radius: sanitize_corner_radius(Some(style)),
            border,
        });
    }
}
