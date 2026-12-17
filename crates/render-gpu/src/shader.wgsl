struct RectInstance {
    @location(0) rect: vec4<f32>,         // physical pixels: x, y, width, height
    @location(1) fill_color: vec4<f32>,
    @location(2) border_color: vec4<f32>,
    @location(3) params: vec4<f32>,       // packed layout: corner_radius, border_width, viewport_w, viewport_h
}

struct RectVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) fill_color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) corner_radius: f32,
    @location(5) border_width: f32,
}

@vertex
fn vs_rect(
    @builtin(vertex_index) vertex_index: u32,
    inst: RectInstance,
) -> RectVertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let unit = corners[vertex_index];
    let px = inst.rect.xy + unit * inst.rect.zw;
    let ndc_x = (px.x / inst.params.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y / inst.params.w) * 2.0;

    var out: RectVertexOutput;
    out.clip_position = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.local_pos = unit * inst.rect.zw;
    out.size = inst.rect.zw;
    out.fill_color = inst.fill_color;
    out.border_color = inst.border_color;
    out.corner_radius = inst.params.x;
    out.border_width = inst.params.y;
    return out;
}

fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = clamp(radius, 0.0, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

@fragment
fn fs_rect(in: RectVertexOutput) -> @location(0) vec4<f32> {
    let half_size = in.size * 0.5;
    let p = in.local_pos - half_size;
    let d = sd_rounded_box(p, half_size, in.corner_radius);

    let outer_alpha = clamp(0.5 - d, 0.0, 1.0);
    if outer_alpha <= 0.0 {
        discard;
    }

    var color = in.fill_color;
    if in.border_width > 0.0 && in.border_color.a > 0.0 {
        let inner_d = d + in.border_width;
        let border_mix = clamp(inner_d + 0.5, 0.0, 1.0);
        if in.fill_color.a <= 0.0 {
            color = vec4<f32>(in.border_color.rgb, in.border_color.a * border_mix);
        } else {
            color = mix(in.fill_color, in.border_color, border_mix);
        }
    }

    let final_alpha = color.a * outer_alpha;
    if final_alpha <= 0.0 {
        discard;
    }
    return vec4<f32>(color.rgb, final_alpha);
}

// Bound as R8Unorm; glyph alpha coverage is sampled from .r.
@group(0) @binding(0)
var glyph_atlas_tex: texture_2d<f32>;

@group(0) @binding(1)
var glyph_atlas_sampler: sampler;

struct GlyphInstance {
    @location(0) rect: vec4<f32>,     // physical pixels: x, y, width, height
    @location(1) uv: vec4<f32>,       // normalized atlas UVs: u0, v0, u1, v1
    @location(2) color: vec4<f32>,
    @location(3) viewport: vec2<f32>,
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
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let unit = corners[vertex_index];
    let px = inst.rect.xy + unit * inst.rect.zw;
    let ndc_x = (px.x / inst.viewport.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y / inst.viewport.y) * 2.0;

    var out: GlyphVertexOutput;
    out.clip_position = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.uv = mix(inst.uv.xy, inst.uv.zw, unit);
    out.color = inst.color;
    return out;
}

@fragment
fn fs_glyph(in: GlyphVertexOutput) -> @location(0) vec4<f32> {
    let sample = textureSample(glyph_atlas_tex, glyph_atlas_sampler, in.uv);
    let alpha = sample.a * in.color.a;
    if alpha <= 0.0 {
        discard;
    }
    return vec4<f32>(sample.rgb * in.color.rgb, alpha);
}

@group(0) @binding(0)
var image_tex: texture_2d<f32>;

@group(0) @binding(1)
var image_sampler: sampler;

struct ImageInstance {
    @location(0) rect: vec4<f32>,   // physical pixels: x, y, width, height
    @location(1) uv: vec4<f32>,     // normalized UVs: u0, v0, u1, v1
    @location(2) params: vec4<f32>, // packed layout: viewport_w, viewport_h, premultiplied (1.0/0.0), opacity
}

struct ImageVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) premultiplied: f32,
    @location(2) opacity: f32,
}

@vertex
fn vs_image(
    @builtin(vertex_index) vertex_index: u32,
    inst: ImageInstance,
) -> ImageVertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let unit = corners[vertex_index];
    let px = inst.rect.xy + unit * inst.rect.zw;
    let ndc_x = (px.x / inst.params.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y / inst.params.y) * 2.0;

    var out: ImageVertexOutput;
    out.clip_position = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.uv = mix(inst.uv.xy, inst.uv.zw, unit);
    out.premultiplied = inst.params.z;
    out.opacity = inst.params.w;
    return out;
}

// Outputs premultiplied RGBA to match PREMULTIPLIED_ALPHA_BLENDING on the image pipeline.
@fragment
fn fs_image(in: ImageVertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSample(image_tex, image_sampler, in.uv);
    let alpha = sampled.a * in.opacity;
    if alpha <= 0.0 {
        discard;
    }
    if in.premultiplied > 0.5 {
        return vec4<f32>(sampled.rgb * in.opacity, alpha);
    }
    return vec4<f32>(sampled.rgb * alpha, alpha);
}
