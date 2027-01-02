const MAX_ROUNDED_CLIPS: u32 = 7u;

struct RoundedClip {
    rect: vec4<f32>,   // physical px: x, y, w, h
    radii: vec4<f32>,  // physical px: tl, tr, br, bl
}

struct ClipUniform {
    count: vec4<u32>,  // .x = active rounded clip count (0..=7)
    clips: array<RoundedClip, 7>,
}

@group(0) @binding(0)
var<uniform> clip_uniform: ClipUniform;

// Signed distance to a rounded box with independent 4-corner radii:
// radii = (top_left, top_right, bottom_right, bottom_left).
fn sd_rounded_box_4(p: vec2<f32>, half_size: vec2<f32>, radii: vec4<f32>) -> f32 {
    let r_top = select(radii.x, radii.y, p.x > 0.0);
    let r_bot = select(radii.w, radii.z, p.x > 0.0);
    let r = clamp(select(r_top, r_bot, p.y > 0.0), 0.0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

// Intersects all active rounded-corner clip regions at framebuffer physical pixel `px`.
fn evaluate_rounded_clips(px: vec2<f32>) -> f32 {
    let count = min(clip_uniform.count.x, MAX_ROUNDED_CLIPS);
    var alpha = 1.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let c = clip_uniform.clips[i];
        if c.rect.z <= 0.0 || c.rect.w <= 0.0 {
            return 0.0;
        }
        let half = c.rect.zw * 0.5;
        let p = px - (c.rect.xy + half);
        let d = sd_rounded_box_4(p, half, c.radii);
        alpha = min(alpha, clamp(0.5 - d, 0.0, 1.0));
        if alpha <= 0.0 {
            return 0.0;
        }
    }
    return alpha;
}

// Exact IEC 61966-2-1 sRGB EOTF used for premultiplied sRGB vector textures on sRGB targets.
fn srgb_to_linear_channel(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if clamped <= 0.04045 {
        return clamped / 12.92;
    }
    return pow((clamped + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear_vec3(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(srgb_to_linear_channel(rgb.r), srgb_to_linear_channel(rgb.g), srgb_to_linear_channel(rgb.b));
}

fn quad_corner(i: u32) -> vec2<f32> {
    return vec2<f32>(select(0.0, 1.0, i == 1u || i == 4u || i == 5u), select(0.0, 1.0, i == 2u || i == 3u || i == 5u));
}

fn px_to_ndc(px: vec2<f32>, viewport: vec2<f32>) -> vec4<f32> {
    return vec4<f32>((px.x / viewport.x) * 2.0 - 1.0, 1.0 - (px.y / viewport.y) * 2.0, 0.0, 1.0);
}

// Smooth Gaussian error-function approximation for analytical SDF box shadows.
fn approx_erf(x: f32) -> f32 {
    let s = sign(x);
    let a = abs(x);
    let t = 1.0 / (1.0 + 0.3275911 * a);
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);
    return s * y;
}

// Clockwise perimeter distance from top-left along the nearest rectangle edge.
fn rect_perimeter_pos(local_pos: vec2<f32>, size: vec2<f32>) -> f32 {
    let d_top = local_pos.y;
    let d_bottom = size.y - local_pos.y;
    let d_left = local_pos.x;
    let d_right = size.x - local_pos.x;
    let min_v = min(d_top, d_bottom);
    let min_h = min(d_left, d_right);
    if min_v <= min_h {
        if d_top <= d_bottom {
            return local_pos.x;
        }
        return size.x + size.y + (size.x - local_pos.x);
    }
    if d_right <= d_left {
        return size.x + local_pos.y;
    }
    return 2.0 * size.x + size.y + (size.y - local_pos.y);
}
