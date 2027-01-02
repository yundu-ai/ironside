//! End-to-end headless GPU pixel readback tests for native GPU vector tessellation
//! (filled polygons, Bezier curves, stroked paths, MSAA 4x anti-aliasing, Earcut hole bridging
//! for single/multi-hole compound shapes, and GPU extended blend modes `Multiply` / `Screen`).

#![cfg(feature = "vector")]

mod blends_and_cache;
mod gradients;
mod paths_and_holes;

pub fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for i in 0..4 {
        assert!(
            actual[i].abs_diff(expected[i]) <= tol,
            "{label}: channel {i} expected {expected:?}, got {actual:?}"
        );
    }
}

pub fn srgb_u8_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb_u8(c: f32) -> u8 {
    let clamped = c.clamp(0.0, 1.0);
    let srgb = if clamped <= 0.003_130_8 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round() as u8
}
