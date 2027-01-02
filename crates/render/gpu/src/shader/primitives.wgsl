// Dual-channel glyph atlas (ADR-0036 §2):
// - Monochrome mask pages use `R8Unorm` (coverage in `.r`, tinted by `in.color.rgb`).
// - Full-color emoji/symbol pages use `Rgba8Unorm(Srgb)` (native colors in `.rgb`, never tinted).
@group(1) @binding(0)
var glyph_atlas_tex: texture_2d<f32>;

@group(1) @binding(1)
var glyph_atlas_sampler: sampler;

struct GlyphInstance {
    @location(0) rect: vec4<f32>,   // physical pixels: x, y, width, height
    @location(1) uv: vec4<f32>,     // normalized atlas UVs: u0, v0, u1, v1
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>, // viewport_w, viewport_h, tx_phys, ty_phys
    @location(4) affine: vec4<f32>, // 2x2 affine linear matrix: a, b, c, d
}

struct GlyphVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vs_glyph(
    @builtin(vertex_index) vertex_index: u32,
    inst: GlyphInstance,
) -> GlyphVertexOutput {
    let unit = quad_corner(vertex_index);
    let local_px = inst.rect.xy + unit * inst.rect.zw;
    let px = vec2<f32>(
        inst.affine.x * local_px.x + inst.affine.z * local_px.y + inst.params.z,
        inst.affine.y * local_px.x + inst.affine.w * local_px.y + inst.params.w,
    );

    var out: GlyphVertexOutput;
    out.clip_position = px_to_ndc(px, inst.params.xy);
    out.uv = mix(inst.uv.xy, inst.uv.zw, unit);
    out.color = inst.color;
    return out;
}

@fragment
fn fs_glyph_mask(in: GlyphVertexOutput) -> @location(0) vec4<f32> {
    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    if clip_a <= 0.0 {
        discard;
    }
    let sample = textureSample(glyph_atlas_tex, glyph_atlas_sampler, in.uv);
    let alpha = sample.r * in.color.a * clip_a;
    if alpha <= 0.0 {
        discard;
    }
    return vec4<f32>(in.color.rgb, alpha);
}

@fragment
fn fs_glyph_color(in: GlyphVertexOutput) -> @location(0) vec4<f32> {
    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    if clip_a <= 0.0 {
        discard;
    }
    let sample = textureSample(glyph_atlas_tex, glyph_atlas_sampler, in.uv);
    let alpha = sample.a * in.color.a * clip_a;
    if alpha <= 0.0 {
        discard;
    }
    return vec4<f32>(sample.rgb, alpha);
}

@group(1) @binding(0)
var image_tex: texture_2d<f32>;

@group(1) @binding(1)
var image_sampler: sampler;

struct ImageInstance {
    @location(0) rect: vec4<f32>,   // physical pixels: x, y, width, height
    @location(1) uv: vec4<f32>,     // normalized UVs: u0, v0, u1, v1
    @location(2) params: vec4<f32>, // viewport_w, viewport_h, alpha_mode (0=straight,1=pm_linear,2=pm_srgb_to_linear), opacity
}

struct ImageVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha_mode: f32,
    @location(2) opacity: f32,
}

@vertex
fn vs_image(
    @builtin(vertex_index) vertex_index: u32,
    inst: ImageInstance,
) -> ImageVertexOutput {
    let unit = quad_corner(vertex_index);
    let px = inst.rect.xy + unit * inst.rect.zw;

    var out: ImageVertexOutput;
    out.clip_position = px_to_ndc(px, inst.params.xy);
    out.uv = mix(inst.uv.xy, inst.uv.zw, unit);
    out.alpha_mode = inst.params.z;
    out.opacity = inst.params.w;
    return out;
}

// Outputs premultiplied RGBA to match PREMULTIPLIED_ALPHA_BLENDING on the image pipeline.
@fragment
fn fs_image(in: ImageVertexOutput) -> @location(0) vec4<f32> {
    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    if clip_a <= 0.0 {
        discard;
    }
    let sampled = textureSample(image_tex, image_sampler, in.uv);
    let mask = in.opacity * clip_a;
    let alpha = sampled.a * mask;
    if alpha <= 0.0 {
        discard;
    }
    if in.alpha_mode > 1.5 {
        // Premultiplied sRGB vector texture rendered onto an sRGB target: unpremultiply, decode to
        // linear light, and re-premultiply in linear space so edges blend without darkening.
        let straight = clamp(sampled.rgb / max(sampled.a, 1e-5), vec3<f32>(0.0), vec3<f32>(1.0));
        let linear_rgb = srgb_to_linear_vec3(straight);
        return vec4<f32>(linear_rgb * alpha, alpha);
    }
    if in.alpha_mode > 0.5 {
        return vec4<f32>(sampled.rgb * mask, alpha);
    }
    return vec4<f32>(sampled.rgb * alpha, alpha);
}

@group(1) @binding(0)
var layer_tex: texture_2d<f32>;

@group(1) @binding(1)
var layer_sampler: sampler;

@group(1) @binding(2)
var backdrop_orig_tex: texture_2d<f32>;

struct LayerInstance {
    @location(0) rect: vec4<f32>,   // physical px: x, y, w, h
    @location(1) radii: vec4<f32>,  // 4-corner radii: tl, tr, br, bl (physical px)
    @location(2) params: vec4<f32>, // vp_w, vp_h, opacity, blur_step
    @location(3) extra: vec4<f32>,  // dir_x, dir_y, texel_w, texel_h
}

struct LayerVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local_pos: vec2<f32>,
    @location(2) size: vec2<f32>,
    @location(3) radii: vec4<f32>,
    @location(4) params: vec4<f32>, // opacity, blur_step, dir_x, dir_y
    @location(5) texel: vec2<f32>,  // texel_w, texel_h
}

@vertex
fn vs_layer(
    @builtin(vertex_index) vertex_index: u32,
    inst: LayerInstance,
) -> LayerVertexOutput {
    let unit = quad_corner(vertex_index);
    let local = unit * inst.rect.zw;
    let px = inst.rect.xy + local;

    var out: LayerVertexOutput;
    out.clip_position = px_to_ndc(px, inst.params.xy);
    out.uv = vec2<f32>(px.x / inst.params.x, px.y / inst.params.y);
    out.local_pos = local;
    out.size = inst.rect.zw;
    out.radii = inst.radii;
    out.params = vec4<f32>(inst.params.z, inst.params.w, inst.extra.x, inst.extra.y);
    out.texel = inst.extra.zw;
    return out;
}

// 9-tap separable Gaussian / Kawase blur pass along (dir_x, dir_y) * blur_step.
@fragment
fn fs_blur(in: LayerVertexOutput) -> @location(0) vec4<f32> {
    let step_uv = vec2<f32>(in.params.z, in.params.w) * in.texel * in.params.y;
    var acc = textureSample(layer_tex, layer_sampler, in.uv) * 0.204164;
    acc += (textureSample(layer_tex, layer_sampler, in.uv + step_uv * 1.0)
          + textureSample(layer_tex, layer_sampler, in.uv - step_uv * 1.0)) * 0.180174;
    acc += (textureSample(layer_tex, layer_sampler, in.uv + step_uv * 2.0)
          + textureSample(layer_tex, layer_sampler, in.uv - step_uv * 2.0)) * 0.123832;
    acc += (textureSample(layer_tex, layer_sampler, in.uv + step_uv * 3.0)
          + textureSample(layer_tex, layer_sampler, in.uv - step_uv * 3.0)) * 0.066282;
    acc += (textureSample(layer_tex, layer_sampler, in.uv + step_uv * 4.0)
          + textureSample(layer_tex, layer_sampler, in.uv - step_uv * 4.0)) * 0.027630;
    return acc;
}

// Blits premultiplied offscreen layer multiplied by opacity and 4-corner rounded-rect clip.
@fragment
fn fs_composite(in: LayerVertexOutput) -> @location(0) vec4<f32> {
    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    if clip_a <= 0.0 {
        discard;
    }
    let half_size = in.size * 0.5;
    let p = in.local_pos - half_size;
    let d = sd_rounded_box_4(p, half_size, in.radii);
    let mask = clamp(0.5 - d, 0.0, 1.0) * clip_a;
    if mask <= 0.0 {
        discard;
    }
    let use_texel = in.texel.x > 0.0 && in.texel.y > 0.0;
    let safe_texel = max(in.texel, vec2<f32>(1.0, 1.0));
    let sample_uv = select(in.uv, in.clip_position.xy / safe_texel, use_texel);
    let sampled = textureSample(layer_tex, layer_sampler, sample_uv);
    let out_color = sampled * (in.params.x * mask);
    if out_color.a <= 0.0 {
        discard;
    }
    return out_color;
}

// Replaces backdrop inside 4-corner rounded rect with blurred ROI snapshot, preserving edges.
@fragment
fn fs_backdrop(in: LayerVertexOutput) -> @location(0) vec4<f32> {
    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    let half_size = in.size * 0.5;
    let p = in.local_pos - half_size;
    let d = sd_rounded_box_4(p, half_size, in.radii);
    let mask = clamp(0.5 - d, 0.0, 1.0) * clip_a * in.params.x;
    let use_roi = in.texel.x > 0.0 && in.texel.y > 0.0;
    let safe_texel = max(in.texel, vec2<f32>(1.0, 1.0));
    let sample_uv = select(
        in.uv,
        clamp((in.clip_position.xy - in.params.zw) / safe_texel, vec2<f32>(0.0), vec2<f32>(1.0)),
        use_roi,
    );
    let orig = textureSample(backdrop_orig_tex, layer_sampler, sample_uv);
    let blurred = textureSample(layer_tex, layer_sampler, sample_uv);
    return mix(orig, blurred, mask);
}

// Native GPU-tessellated vector triangle pipeline (solid + 2..=8 stop linear/radial gradients,
// MSAA-compatible, clipped by group 0 rounded-rect stack).
const MAX_VECTOR_GRADIENT_STOPS: u32 = 8u;

struct VectorGradientUniform {
    // .x = mode (0=solid, 1=linear, 2=radial), .y = stop_count (2..=8), .z = spread (0=clamp, 1=repeat, 2=reflect)
    header: vec4<u32>,
    // linear: (start_x, start_y, end_x, end_y) physical px; radial: (center_x, center_y, radius_px, 0)
    geom: vec4<f32>,
    stop_colors: array<vec4<f32>, 8>,
    stop_offsets: array<vec4<f32>, 2>,
}

@group(1) @binding(0)
var<uniform> vector_gradient: VectorGradientUniform;

struct VectorVertex {
    @location(0) ndc_pos: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) local_pos: vec2<f32>,
}

struct VectorVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) local_pos: vec2<f32>,
}

fn apply_gradient_spread(t: f32, spread: u32) -> f32 {
    if spread == 1u {
        return fract(t);
    }
    if spread == 2u {
        let m = t - 2.0 * floor(t * 0.5);
        return select(2.0 - m, m, m <= 1.0);
    }
    return clamp(t, 0.0, 1.0);
}

fn gradient_stop_offset(idx: u32) -> f32 {
    let v = vector_gradient.stop_offsets[idx >> 2u];
    let lane = idx & 3u;
    if lane == 0u {
        return v.x;
    }
    if lane == 1u {
        return v.y;
    }
    if lane == 2u {
        return v.z;
    }
    return v.w;
}

fn sample_vector_gradient(local_pos: vec2<f32>) -> vec4<f32> {
    let mode = vector_gradient.header.x;
    var raw_t = 0.0;
    if mode == 1u {
        let start = vector_gradient.geom.xy;
        let end = vector_gradient.geom.zw;
        let delta = end - start;
        let len_sq = dot(delta, delta);
        raw_t = select(0.0, dot(local_pos - start, delta) / len_sq, len_sq > 1e-6);
    } else {
        let center = vector_gradient.geom.xy;
        let radius = max(vector_gradient.geom.z, 1e-4);
        raw_t = length(local_pos - center) / radius;
    }
    let t = apply_gradient_spread(raw_t, vector_gradient.header.z);
    let count = clamp(vector_gradient.header.y, 2u, MAX_VECTOR_GRADIENT_STOPS);
    var color = vector_gradient.stop_colors[0];
    var prev_off = gradient_stop_offset(0u);
    if t <= prev_off {
        return color;
    }
    for (var i = 1u; i < count; i = i + 1u) {
        let next_off = gradient_stop_offset(i);
        let next_color = vector_gradient.stop_colors[i];
        if t <= next_off {
            let span = max(next_off - prev_off, 1e-5);
            let frac = clamp((t - prev_off) / span, 0.0, 1.0);
            return mix(color, next_color, frac);
        }
        color = next_color;
        prev_off = next_off;
    }
    return color;
}

@vertex
fn vs_vector(v: VectorVertex) -> VectorVertexOutput {
    var out: VectorVertexOutput;
    out.clip_position = vec4<f32>(v.ndc_pos, 0.0, 1.0);
    out.color = v.color;
    out.local_pos = v.local_pos;
    return out;
}

@fragment
fn fs_vector(in: VectorVertexOutput) -> @location(0) vec4<f32> {
    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    if clip_a <= 0.0 {
        discard;
    }
    var base = in.color;
    if vector_gradient.header.x != 0u {
        base = sample_vector_gradient(in.local_pos);
    }
    let alpha = base.a * clip_a;
    if alpha <= 0.0 {
        discard;
    }
    return vec4<f32>(base.rgb, alpha);
}
