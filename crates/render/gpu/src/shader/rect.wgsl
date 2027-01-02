struct RectInstance {
    @location(0) rect: vec4<f32>,         // physical pixels: x, y, width, height
    @location(1) fill_color: vec4<f32>,   // solid fill / gradient start / shadow color
    @location(2) border_color: vec4<f32>, // border color / gradient end / inset hole
    @location(3) radii: vec4<f32>,        // 4-corner radii: tl, tr, br, bl (physical px)
    @location(4) params: vec4<f32>,       // border_width_or_blur, mode (0..4), vp_w, vp_h
    @location(5) extra: vec4<f32>,        // mode-specific x, y, reserved, rot_rad
}

struct RectVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) fill_color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) radii: vec4<f32>,
    @location(5) params: vec4<f32>,       // border_width_or_blur, mode, extra.x, extra.y
}

@vertex
fn vs_rect(
    @builtin(vertex_index) vertex_index: u32,
    inst: RectInstance,
) -> RectVertexOutput {
    let unit = quad_corner(vertex_index);
    let local = unit * inst.rect.zw;
    let center = inst.rect.xy + inst.rect.zw * 0.5;
    let rel = local - inst.rect.zw * 0.5;
    let angle = inst.extra.w;
    var px: vec2<f32>;
    if inst.params.y > 4.5 {
        let raw_px = inst.rect.xy + local;
        px = vec2<f32>(
            inst.border_color.x * raw_px.x + inst.border_color.z * raw_px.y + inst.extra.x,
            inst.border_color.y * raw_px.x + inst.border_color.w * raw_px.y + inst.extra.y,
        );
    } else if abs(angle) > 1e-5 {
        let c = cos(angle);
        let s = sin(angle);
        px = center + vec2<f32>(rel.x * c - rel.y * s, rel.x * s + rel.y * c);
    } else {
        px = inst.rect.xy + local;
    }

    var out: RectVertexOutput;
    out.clip_position = px_to_ndc(px, inst.params.zw);
    out.local_pos = local;
    out.size = inst.rect.zw;
    out.fill_color = inst.fill_color;
    out.border_color = inst.border_color;
    out.radii = inst.radii;
    out.params = vec4<f32>(inst.params.x, inst.params.y, inst.extra.x, inst.extra.y);
    return out;
}

@fragment
fn fs_rect(in: RectVertexOutput) -> @location(0) vec4<f32> {
    let clip_a = evaluate_rounded_clips(in.clip_position.xy);
    if clip_a <= 0.0 {
        discard;
    }

    let half_size = in.size * 0.5;
    let p = in.local_pos - half_size;
    let mode = in.params.y;

    // Mode 5: Arbitrary 2D-affine solid rounded rectangle (text decorations & span backgrounds).
    if mode > 4.5 {
        let d = sd_rounded_box_4(p, half_size, in.radii);
        let outer_alpha = clamp(0.5 - d, 0.0, 1.0);
        let final_alpha = in.fill_color.a * outer_alpha * clip_a;
        if final_alpha <= 0.0 {
            discard;
        }
        return vec4<f32>(in.fill_color.rgb, final_alpha);
    }

    // Mode 4: Analytical Gaussian SDF inward/inset shadow clipped strictly inside the 4-corner box.
    if mode > 3.5 {
        let d_outer = sd_rounded_box_4(p, half_size, in.radii);
        let outer_alpha = clamp(0.5 - d_outer, 0.0, 1.0);
        if outer_alpha <= 0.0 {
            discard;
        }
        let offset = in.border_color.xy;
        let hole_half = in.border_color.zw;
        let spread = in.params.z;
        let blur = max(in.params.x, 0.0);
        let hole_radii = max(in.radii - vec4<f32>(spread), vec4<f32>(0.0));
        let d_hole = sd_rounded_box_4(p - offset, hole_half, hole_radii);
        var coverage: f32;
        if blur <= 0.5 {
            coverage = clamp(0.5 + d_hole, 0.0, 1.0);
        } else {
            let sigma = max(blur * 0.5, 0.5);
            coverage = 0.5 * (1.0 + approx_erf(d_hole / (sigma * 1.41421356)));
        }
        let final_alpha = in.fill_color.a * coverage * outer_alpha * clip_a;
        if final_alpha <= 0.001 {
            discard;
        }
        return vec4<f32>(in.fill_color.rgb, final_alpha);
    }

    // Mode 3: Smooth fragment-shader radial gradient with 4-corner SDF clipping.
    if mode > 2.5 {
        let d = sd_rounded_box_4(p, half_size, in.radii);
        let outer_alpha = clamp(0.5 - d, 0.0, 1.0);
        if outer_alpha <= 0.0 {
            discard;
        }
        let center_px = in.params.zw * in.size;
        let max_dx = max(center_px.x, in.size.x - center_px.x);
        let max_dy = max(center_px.y, in.size.y - center_px.y);
        let max_dist = max(length(vec2<f32>(max_dx, max_dy)), 1e-4);
        let t = clamp(length(in.local_pos - center_px) / max_dist, 0.0, 1.0);
        let grad_color = mix(in.fill_color, in.border_color, t);
        let final_alpha = grad_color.a * outer_alpha * clip_a;
        if final_alpha <= 0.0 {
            discard;
        }
        return vec4<f32>(grad_color.rgb, final_alpha);
    }

    // Mode 2: Analytical Gaussian SDF BoxShadow.
    if mode > 1.5 {
        let inner_half = in.params.zw;
        let blur = max(in.params.x, 0.0);
        let d = sd_rounded_box_4(p, inner_half, in.radii);
        var coverage: f32;
        if blur <= 0.5 {
            coverage = clamp(0.5 - d, 0.0, 1.0);
        } else {
            let sigma = max(blur * 0.5, 0.5);
            coverage = 0.5 * (1.0 - approx_erf(d / (sigma * 1.41421356)));
        }
        let final_alpha = in.fill_color.a * coverage * clip_a;
        if final_alpha <= 0.001 {
            discard;
        }
        return vec4<f32>(in.fill_color.rgb, final_alpha);
    }

    let d = sd_rounded_box_4(p, half_size, in.radii);
    let outer_alpha = clamp(0.5 - d, 0.0, 1.0);
    if outer_alpha <= 0.0 {
        discard;
    }

    // Mode 1: Arbitrary-angle smooth linear gradient with 4-corner SDF clipping.
    if mode > 0.5 {
        let dir = in.params.zw;
        let extent = abs(dir.x) * half_size.x + abs(dir.y) * half_size.y;
        let proj = dot(p, dir);
        let t = select(0.5, clamp((proj + extent) / max(2.0 * extent, 1e-4), 0.0, 1.0), extent > 1e-4);
        let grad_color = mix(in.fill_color, in.border_color, t);
        let final_alpha = grad_color.a * outer_alpha * clip_a;
        if final_alpha <= 0.0 {
            discard;
        }
        return vec4<f32>(grad_color.rgb, final_alpha);
    }

    // Mode 0: Solid 4-corner rounded rectangle + crisp border (Solid/Dashed/Dotted/Double).
    var color = in.fill_color;
    let border_width = in.params.x;
    if border_width > 0.0 && in.border_color.a > 0.0 {
        let inner_d = d + border_width;
        var border_mix = clamp(inner_d + 0.5, 0.0, 1.0);
        let border_style = in.params.z;
        if border_style > 0.5 {
            if border_style > 2.5 {
                // Double: two concentric strokes (outer third + inner third, transparent middle third).
                let third = border_width / 3.0;
                let outer_stroke = clamp(d + third + 0.5, 0.0, 1.0);
                let inner_outer = clamp(-2.0 * third - d + 0.5, 0.0, 1.0);
                let inner_inner = clamp(inner_d + 0.5, 0.0, 1.0);
                border_mix = max(outer_stroke, min(inner_outer, inner_inner));
            } else {
                let dpi = select(in.params.w, 1.0, in.params.w <= 0.0);
                let is_dotted = border_style > 1.5;
                let dash_len = select(8.0, 2.0, is_dotted) * dpi;
                let gap_len = select(5.0, 4.0, is_dotted) * dpi;
                let period = dash_len + gap_len;
                let perim = rect_perimeter_pos(in.local_pos, in.size);
                let phase = perim - floor(perim / period) * period;
                border_mix = border_mix * select(0.0, 1.0, phase < dash_len);
            }
        }
        if in.fill_color.a <= 0.0 {
            color = vec4<f32>(in.border_color.rgb, in.border_color.a * border_mix);
        } else {
            color = mix(in.fill_color, in.border_color, border_mix);
        }
    }

    let final_alpha = color.a * outer_alpha * clip_a;
    if final_alpha <= 0.0 {
        discard;
    }
    return vec4<f32>(color.rgb, final_alpha);
}
