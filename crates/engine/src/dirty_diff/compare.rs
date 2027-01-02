use ironside_core::geometry::{Rect, Transform};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::CornerRadii;

use super::bounds::{
    expand, intersect, path_aabb, rich_text_aabb, shadow_aabb, text_aabb, transform_aabb,
};

const AA_PAD: f32 = 1.0;

pub(super) struct Entry<'a> {
    scene: &'a RenderScene,
    idx: usize,
    clip_ctx: u64,
    layer_ctx: u64,
    bounds: Option<Rect<f32>>,
}

fn same(a: &Entry<'_>, b: &Entry<'_>) -> bool {
    let (sa, sb, ia, ib) = (a.scene, b.scene, a.idx, b.idx);
    a.clip_ctx == b.clip_ctx
        && a.layer_ctx == b.layer_ctx
        && sa.draw_calls[ia] == sb.draw_calls[ib]
        && sa.draw_meta_for(ia) == sb.draw_meta_for(ib)
}

fn is_stack_op(call: &DrawCall) -> bool {
    matches!(
        call,
        DrawCall::PushClip(_) | DrawCall::PopClip | DrawCall::PushLayer { .. } | DrawCall::PopLayer
    )
}

fn same_raw(prev: &RenderScene, pi: usize, next: &RenderScene, ni: usize) -> bool {
    prev.draw_calls[pi] == next.draw_calls[ni] && prev.draw_meta_for(pi) == next.draw_meta_for(ni)
}

fn primitive_bounds(
    scene: &RenderScene,
    idx: usize,
    active_clip: Option<Rect<f32>>,
    clip_rect: Option<Rect<f32>>,
) -> Option<Rect<f32>> {
    let active = active_clip?;
    let tr = scene.draw_transform_for(idx);
    match &scene.draw_calls[idx] {
        DrawCall::Rectangle { rect, .. }
        | DrawCall::GradientRect { rect, .. }
        | DrawCall::RadialGradientRect { rect, .. }
        | DrawCall::InsetShadow { rect, .. }
        | DrawCall::Image { rect, .. }
        | DrawCall::VectorGraphic { rect, .. } => {
            transform_aabb(*rect, tr).and_then(|r| intersect(active, expand(r, AA_PAD)))
        }
        DrawCall::BoxShadow { rect, shadow, .. } => {
            shadow_aabb(*rect, *shadow, tr).and_then(|r| intersect(active, r))
        }
        DrawCall::Text {
            position,
            text,
            font_size,
            ..
        } => {
            let ts = scene.text_style_for(idx);
            text_aabb(*position, text, *font_size, ts, tr, clip_rect)
                .and_then(|r| intersect(active, r))
        }
        DrawCall::RichText {
            position,
            spans,
            font_size,
            ..
        } => {
            let ts = scene.text_style_for(idx);
            rich_text_aabb(*position, spans, *font_size, ts, tr, clip_rect)
                .and_then(|r| intersect(active, r))
        }
        DrawCall::Path {
            path, stroke_width, ..
        } => path_aabb(path, *stroke_width, tr).and_then(|r| intersect(active, r)),
        DrawCall::PushClip(_)
        | DrawCall::PopClip
        | DrawCall::PushLayer { .. }
        | DrawCall::PopLayer => None,
    }
}

fn flat_call_bounds(scene: &RenderScene, idx: usize, vp: Rect<f32>) -> Option<Rect<f32>> {
    primitive_bounds(scene, idx, Some(vp), None).and_then(|r| intersect(r, vp))
}

/// Fast path when neither scene contains clip/layer stack operations: skips identical prefix and
/// suffix draw calls without computing AABBs or allocating full `Vec<Entry>` tables.
pub(super) fn try_diff_flat_scenes(
    prev: &RenderScene,
    next: &RenderScene,
    vp: Rect<f32>,
    dirty: &mut Vec<Rect<f32>>,
) -> bool {
    if prev.draw_calls.iter().any(is_stack_op) || next.draw_calls.iter().any(is_stack_op) {
        return false;
    }
    let plen = prev.draw_calls.len();
    let nlen = next.draw_calls.len();
    let min_len = plen.min(nlen);
    let mut pre = 0;
    while pre < min_len && same_raw(prev, pre, next, pre) {
        pre += 1;
    }
    let mut suf = 0;
    while suf < (min_len - pre) && same_raw(prev, plen - 1 - suf, next, nlen - 1 - suf) {
        suf += 1;
    }
    let p_end = plen - suf;
    let n_end = nlen - suf;
    if p_end - pre == n_end - pre {
        for i in pre..p_end {
            if !same_raw(prev, i, next, i) {
                dirty.extend(flat_call_bounds(prev, i, vp));
                dirty.extend(flat_call_bounds(next, i, vp));
            }
        }
        return true;
    }
    let p_mid: Vec<Entry<'_>> = (pre..p_end)
        .map(|idx| Entry {
            scene: prev,
            idx,
            clip_ctx: 0,
            layer_ctx: 0,
            bounds: flat_call_bounds(prev, idx, vp),
        })
        .collect();
    let n_mid: Vec<Entry<'_>> = (pre..n_end)
        .map(|idx| Entry {
            scene: next,
            idx,
            clip_ctx: 0,
            layer_ctx: 0,
            bounds: flat_call_bounds(next, idx, vp),
        })
        .collect();
    diff_items(&p_mid, &n_mid, dirty);
    true
}

pub(super) fn analyze_scene(
    scene: &RenderScene,
    vp: Rect<f32>,
) -> (Vec<Entry<'_>>, Vec<(Rect<f32>, f32)>) {
    let mut items = Vec::with_capacity(scene.draw_calls.len());
    let mut clips: Vec<(Option<Rect<f32>>, u64)> = vec![(Some(vp), 0)];
    let mut layers = vec![0u64];
    let mut blurs = Vec::new();

    for (idx, call) in scene.draw_calls.iter().enumerate() {
        let (active_clip, clip_ctx) = clips.last().copied().unwrap_or((Some(vp), 0));
        let layer_ctx = layers.last().copied().unwrap_or(0);
        let tr = scene.draw_transform_for(idx);
        let rad = scene.corner_radii_for(idx);
        let clip_rect = (clips.len() > 1).then_some(active_clip).flatten();

        let raw = match call {
            DrawCall::PushClip(c) => {
                let nxt = active_clip
                    .and_then(|a| transform_aabb(c.rect, tr).and_then(|r| intersect(a, r)));
                let v = [
                    c.rect.x,
                    c.rect.y,
                    c.rect.width,
                    c.rect.height,
                    c.corner_radius,
                ];
                clips.push((nxt, hash_ctx(clip_ctx, &v, rad, tr)));
                nxt
            }
            DrawCall::PopClip => {
                if clips.len() > 1 {
                    clips.pop();
                }
                None
            }
            DrawCall::PushLayer {
                rect: r,
                opacity,
                backdrop_blur: bl,
                corner_radius,
            } => {
                let base = transform_aabb(*r, tr).unwrap_or(vp);
                let b = if bl.is_finite() && *bl > 0.0 {
                    *bl
                } else {
                    0.0
                };
                let pad = if b > 0.0 {
                    (b * 2.0).ceil() + 2.0
                } else {
                    AA_PAD
                };
                if b > 0.0
                    && let Some(c) = active_clip.and_then(|a| intersect(a, base))
                {
                    blurs.push((c, pad));
                }
                let op = *opacity * scene.opacity_for(idx);
                let v = [r.x, r.y, r.width, r.height, op, b, *corner_radius];
                layers.push(hash_ctx(layer_ctx, &v, rad, tr));
                active_clip.and_then(|a| intersect(a, expand(base, pad)))
            }
            DrawCall::PopLayer => {
                if layers.len() > 1 {
                    layers.pop();
                }
                None
            }
            _ => primitive_bounds(scene, idx, active_clip, clip_rect),
        };

        items.push(Entry {
            scene,
            idx,
            clip_ctx,
            layer_ctx,
            bounds: raw.and_then(|r| intersect(r, vp)),
        });
    }
    (items, blurs)
}

pub(super) fn diff_items(prev: &[Entry<'_>], next: &[Entry<'_>], dirty: &mut Vec<Rect<f32>>) {
    let min_len = prev.len().min(next.len());
    let (mut pre, mut suf) = (0, 0);
    while pre < min_len && same(&prev[pre], &next[pre]) {
        pre += 1;
    }
    while suf < (min_len - pre) && same(&prev[prev.len() - 1 - suf], &next[next.len() - 1 - suf]) {
        suf += 1;
    }
    let (pm, nm) = (&prev[pre..prev.len() - suf], &next[pre..next.len() - suf]);
    if pm.len() == nm.len() {
        for (a, b) in pm.iter().zip(nm.iter()).filter(|(a, b)| !same(a, b)) {
            dirty.extend(a.bounds);
            dirty.extend(b.bounds);
        }
        return;
    }
    let (mut i, mut j) = (0, 0);
    while i < pm.len() && j < nm.len() {
        if same(&pm[i], &nm[j]) {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let dn = (1..=16).find(|&d| j + d < nm.len() && same(&pm[i], &nm[j + d]));
        let dp = (1..=16).find(|&d| i + d < pm.len() && same(&pm[i + d], &nm[j]));
        if let Some(n) = dn
            && dp.is_none_or(|p| n <= p)
        {
            dirty.extend(nm[j..j + n].iter().filter_map(|e| e.bounds));
            j += n;
        } else if let Some(p) = dp {
            dirty.extend(pm[i..i + p].iter().filter_map(|e| e.bounds));
            i += p;
        } else {
            dirty.extend(pm[i].bounds);
            dirty.extend(nm[j].bounds);
            (i, j) = (i + 1, j + 1);
        }
    }
    dirty.extend(pm[i..].iter().filter_map(|e| e.bounds));
    dirty.extend(nm[j..].iter().filter_map(|e| e.bounds));
}

fn hash_ctx(parent: u64, vals: &[f32], rad: Option<CornerRadii>, tr: Option<Transform>) -> u64 {
    let mut h = parent ^ 0xcbf2_9ce4_8422_2325;
    let mut mix = |xs: &[f32]| {
        for &v in xs {
            let bits = if v == 0.0 { 0 } else { v.to_bits() };
            h = (h ^ u64::from(bits)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    mix(vals);
    if let Some(r) = rad {
        mix(&[1.0, r.top_left, r.top_right, r.bottom_right, r.bottom_left]);
    }
    if let Some(t) = tr {
        mix(&[2.0, t.a, t.b, t.c, t.d, t.e, t.f]);
    }
    h
}
