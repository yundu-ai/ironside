const MAX_ROUNDED_CLIPS: u32 = 7u;

struct RoundedClip {
    rect: vec4<f32>,
    radii: vec4<f32>,
}

struct ClipUniform {
    count: vec4<u32>,
    clips: array<RoundedClip, 7>,
}

@group(0) @binding(0)
var<uniform> clip_uniform: ClipUniform;

@group(1) @binding(0)
var yuv_y_tex: texture_2d<f32>;

@group(1) @binding(1)
var yuv_uv_tex: texture_2d<f32>;

@group(1) @binding(2)
var yuv_sampler: sampler;

fn sd_rounded_box_4(p: vec2<f32>, half_size: vec2<f32>, radii: vec4<f32>) -> f32 {
    let r_top = select(radii.x, radii.y, p.x > 0.0);
    let r_bot = select(radii.w, radii.z, p.x > 0.0);
    let r = clamp(select(r_top, r_bot, p.y > 0.0), 0.0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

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

fn srgb_to_linear_channel(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if clamped <= 0.04045 {
        return clamped / 12.92;
    }
    return pow((clamped + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear_vec3(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_to_linear_channel(rgb.r),
        srgb_to_linear_channel(rgb.g),
        srgb_to_linear_channel(rgb.b),
    );
}

fn quad_corner(i: u32) -> vec2<f32> {
    return vec2<f32>(
        select(0.0, 1.0, i == 1u || i == 4u || i == 5u),
        select(0.0, 1.0, i == 2u || i == 3u || i == 5u),
    );
}

fn px_to_ndc(px: vec2<f32>, viewport: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(
        (px.x / viewport.x) * 2.0 - 1.0,
        1.0 - (px.y / viewport.y) * 2.0,
        0.0,
        1.0,
    );
}

// Decodes an MSB-aligned 10-bit P010 little-endian sample split across two UNORM8 channels.
fn decode_p010_pair(lo_norm: f32, hi_norm: f32) -> f32 {
    let lo = round(lo_norm * 255.0);
    let hi = round(hi_norm * 255.0);
    let val10 = hi * 4.0 + floor(lo / 64.0);
    return val10 / 1023.0;
}

fn sample_p010_y(uv: vec2<f32>) -> f32 {
    let dims = vec2<i32>(textureDimensions(yuv_y_tex, 0));
    let max_coord = max(dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let pos = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(dims) - vec2<f32>(0.5);
    let p0 = clamp(vec2<i32>(floor(pos)), vec2<i32>(0, 0), max_coord);
    let p1 = clamp(p0 + vec2<i32>(1, 1), vec2<i32>(0, 0), max_coord);
    let f = clamp(pos - floor(pos), vec2<f32>(0.0), vec2<f32>(1.0));
    let s00 = textureLoad(yuv_y_tex, p0, 0);
    let s10 = textureLoad(yuv_y_tex, vec2<i32>(p1.x, p0.y), 0);
    let s01 = textureLoad(yuv_y_tex, vec2<i32>(p0.x, p1.y), 0);
    let s11 = textureLoad(yuv_y_tex, p1, 0);
    let v00 = decode_p010_pair(s00.r, s00.g);
    let v10 = decode_p010_pair(s10.r, s10.g);
    let v01 = decode_p010_pair(s01.r, s01.g);
    let v11 = decode_p010_pair(s11.r, s11.g);
    return mix(mix(v00, v10, f.x), mix(v01, v11, f.x), f.y);
}

fn sample_p010_uv(uv: vec2<f32>) -> vec2<f32> {
    let dims = vec2<i32>(textureDimensions(yuv_uv_tex, 0));
    let max_coord = max(dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let pos = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(dims) - vec2<f32>(0.5);
    let p0 = clamp(vec2<i32>(floor(pos)), vec2<i32>(0, 0), max_coord);
    let p1 = clamp(p0 + vec2<i32>(1, 1), vec2<i32>(0, 0), max_coord);
    let f = clamp(pos - floor(pos), vec2<f32>(0.0), vec2<f32>(1.0));
    let s00 = textureLoad(yuv_uv_tex, p0, 0);
    let s10 = textureLoad(yuv_uv_tex, vec2<i32>(p1.x, p0.y), 0);
    let s01 = textureLoad(yuv_uv_tex, vec2<i32>(p0.x, p1.y), 0);
    let s11 = textureLoad(yuv_uv_tex, p1, 0);
    let u00 = decode_p010_pair(s00.r, s00.g);
    let u10 = decode_p010_pair(s10.r, s10.g);
    let u01 = decode_p010_pair(s01.r, s01.g);
    let u11 = decode_p010_pair(s11.r, s11.g);
    let v00 = decode_p010_pair(s00.b, s00.a);
    let v10 = decode_p010_pair(s10.b, s10.a);
    let v01 = decode_p010_pair(s01.b, s01.a);
    let v11 = decode_p010_pair(s11.b, s11.a);
    let cb = mix(mix(u00, u10, f.x), mix(u01, u11, f.x), f.y);
    let cr = mix(mix(v00, v10, f.x), mix(v01, v11, f.x), f.y);
    return vec2<f32>(cb, cr);
}

struct YuvInstance {
    @location(0) rect: vec4<f32>,
    @location(1) uv: vec4<f32>,
    @location(2) params: vec4<f32>,   // vp_w, vp_h, opacity, is_srgb_target
    @location(3) yuv_mode: vec4<f32>, // format (0=NV12,1=P010), color_space (0=BT709,1=BT2020), range (0=Limited,1=Full), reserved
}

struct YuvVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) params: vec2<f32>,   // opacity, is_srgb_target
    @location(2) yuv_mode: vec3<f32>, // format, color_space, range
}

@vertex
fn vs_yuv(
    @builtin(vertex_index) vertex_index: u32,
    inst: YuvInstance,
) -> YuvVertexOutput {
    let unit = quad_corner(vertex_index);
    let px = inst.rect.xy + unit * inst.rect.zw;

    var out: YuvVertexOutput;
    out.clip_position = px_to_ndc(px, inst.params.xy);
    out.uv = mix(inst.uv.xy, inst.uv.zw, unit);
    out.params = inst.params.zw;
    out.yuv_mode = inst.yuv_mode.xyz;
    return out;
}

@fragment
fn fs_yuv(in: YuvVertexOutput) -> @location(0) vec4<f32> {
    // Sample unconditionally in uniform control flow for strict WGSL validation across all backends.
    let nv12_y = textureSample(yuv_y_tex, yuv_sampler, in.uv).r;
    let nv12_uv = textureSample(yuv_uv_tex, yuv_sampler, in.uv).rg;

    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    let alpha = in.params.x * clip_a;
    if alpha <= 0.0 {
        discard;
    }

    let is_p010 = in.yuv_mode.x > 0.5;
    let is_bt2020 = in.yuv_mode.y > 0.5;
    let is_full_range = in.yuv_mode.z > 0.5;

    var y_raw: f32;
    var uv_raw: vec2<f32>;
    if is_p010 {
        y_raw = sample_p010_y(in.uv);
        uv_raw = sample_p010_uv(in.uv);
    } else {
        y_raw = nv12_y;
        uv_raw = nv12_uv;
    }

    var y: f32;
    var cb: f32;
    var cr: f32;
    if is_p010 {
        if is_full_range {
            y = clamp(y_raw, 0.0, 1.0);
            cb = uv_raw.x - (512.0 / 1023.0);
            cr = uv_raw.y - (512.0 / 1023.0);
        } else {
            y = clamp((y_raw - (64.0 / 1023.0)) * (1023.0 / 876.0), 0.0, 1.0);
            cb = (uv_raw.x - (512.0 / 1023.0)) * (1023.0 / 896.0);
            cr = (uv_raw.y - (512.0 / 1023.0)) * (1023.0 / 896.0);
        }
    } else {
        if is_full_range {
            y = clamp(y_raw, 0.0, 1.0);
            cb = uv_raw.x - (128.0 / 255.0);
            cr = uv_raw.y - (128.0 / 255.0);
        } else {
            y = clamp((y_raw - (16.0 / 255.0)) * (255.0 / 219.0), 0.0, 1.0);
            cb = (uv_raw.x - (128.0 / 255.0)) * (255.0 / 224.0);
            cr = (uv_raw.y - (128.0 / 255.0)) * (255.0 / 224.0);
        }
    }

    var rgb_srgb: vec3<f32>;
    if is_bt2020 {
        rgb_srgb = vec3<f32>(
            y + 1.4746 * cr,
            y - 0.16455313 * cb - 0.57135313 * cr,
            y + 1.8814 * cb,
        );
    } else {
        rgb_srgb = vec3<f32>(
            y + 1.5748 * cr,
            y - 0.18732427 * cb - 0.46812427 * cr,
            y + 1.8556 * cb,
        );
    }
    rgb_srgb = clamp(rgb_srgb, vec3<f32>(0.0), vec3<f32>(1.0));

    let rgb_out = select(rgb_srgb, srgb_to_linear_vec3(rgb_srgb), in.params.y > 0.5);
    return vec4<f32>(rgb_out * alpha, alpha);
}
