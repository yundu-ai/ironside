//! Ironside RenderScene
//!
//! 与具体 Renderer 解耦的视觉场景描述。

#[allow(clippy::module_inception)]
mod scene;

pub use crate::style::Color;
pub use scene::{Clip, DrawCall, ImageId, PathOp, RenderScene, TransformOp};

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use crate::geometry::Rect;

    use super::*;

    #[test]
    fn test_render_scene() {
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            color: Color::rgb(255, 0, 0),
            corner_radius: 4.0,
            border: None,
        });
        assert_eq!(scene.draw_calls.len(), 1);
    }

    #[test]
    fn test_color() {
        assert_eq!(TypeId::of::<Color>(), TypeId::of::<crate::style::Color>());
        let c = Color::rgb(255, 128, 0);
        assert_eq!(c.r, 255);
        assert_eq!(c.g, 128);
        assert_eq!(c.b, 0);
        assert_eq!(c.a, 255);
    }
}
