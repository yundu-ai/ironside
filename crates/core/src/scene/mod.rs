//! Backend-agnostic visual scene description.

mod draw_call;
mod meta;
#[cfg(test)]
mod tests;
mod types;

pub use crate::style::{Color, RadialGradient};
pub use draw_call::{Clip, DrawCall, ImageId, PathOp, TransformOp};
pub use meta::{DrawMeta, NO_DRAW_META, SceneCursor, SceneTextStyle};
pub use types::RenderScene;
