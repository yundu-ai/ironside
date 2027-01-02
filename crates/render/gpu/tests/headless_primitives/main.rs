use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{Clip, Color, DrawCall, ImageId, PathOp, RenderScene};
use ironside_core::style::{Border, BorderStyle};
use ironside_render_gpu::GpuRenderer;

mod part_1;
mod part_2;
mod part_3;

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for i in 0..4 {
        assert!(
            actual[i].abs_diff(expected[i]) <= tol,
            "{label}: channel {i} expected {expected:?}, got {actual:?}"
        );
    }
}
