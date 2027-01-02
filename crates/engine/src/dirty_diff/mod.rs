//! Frame-to-frame [`RenderScene`] dirty-region differencing (ADR-0029 §4).

mod bounds;
mod compare;
#[cfg(test)]
mod tests;

use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::RenderScene;

use bounds::{expand, intersect, merge_rects, overlaps};
use compare::{analyze_scene, diff_items, try_diff_flat_scenes};

/// Default upper bound on merged dirty rectangles before degrading to [`DirtyRegions::FullFrame`].
pub const DEFAULT_MAX_DIRTY_RECTS: usize = 8;

/// Result of diffing two consecutive [`RenderScene`] frames.
#[derive(Debug, Clone, PartialEq)]
pub enum DirtyRegions {
    /// Both scenes produce identical visual output; no rasterization is required.
    Clean,
    /// Only the listed logical-pixel regions changed (bounded by `max_rects`).
    Regions(Vec<Rect<f32>>),
    /// Full viewport redraw is required (initial frame, global transform/clip change, or > `max_rects`).
    FullFrame,
}

impl DirtyRegions {
    pub fn is_clean(&self) -> bool {
        matches!(self, Self::Clean)
    }

    pub fn is_full_frame(&self) -> bool {
        matches!(self, Self::FullFrame)
    }

    pub fn rects(&self) -> &[Rect<f32>] {
        match self {
            Self::Regions(rects) => rects,
            Self::Clean | Self::FullFrame => &[],
        }
    }
}

/// Computes merged logical-pixel dirty regions between `prev` and `next` within `viewport`.
pub fn diff_render_scenes(
    prev: Option<&RenderScene>,
    next: &RenderScene,
    viewport: Size<f32>,
    max_rects: usize,
) -> DirtyRegions {
    let Some(prev) = prev else {
        return DirtyRegions::FullFrame;
    };
    if prev == next {
        return DirtyRegions::Clean;
    }
    let valid_vp = viewport.width.is_finite()
        && viewport.height.is_finite()
        && viewport.width > 0.0
        && viewport.height > 0.0;
    if !valid_vp || max_rects == 0 || prev.transforms != next.transforms || prev.clips != next.clips
    {
        return DirtyRegions::FullFrame;
    }

    let vp = Rect::new(0.0, 0.0, viewport.width, viewport.height);
    let mut dirty = Vec::new();
    if prev.cursor != next.cursor {
        for c in [prev.cursor, next.cursor].into_iter().flatten() {
            if c.position.x.is_finite() && c.position.y.is_finite() {
                let r = Rect::new(c.position.x - 2.0, c.position.y - 2.0, 20.0, 28.0);
                dirty.extend(intersect(r, vp));
            }
        }
    }
    let (p_blurs, n_blurs) = if try_diff_flat_scenes(prev, next, vp, &mut dirty) {
        (Vec::new(), Vec::new())
    } else {
        let (p_items, p_blurs) = analyze_scene(prev, vp);
        let (n_items, n_blurs) = analyze_scene(next, vp);
        diff_items(&p_items, &n_items, &mut dirty);
        (p_blurs, n_blurs)
    };
    if dirty.is_empty() {
        return DirtyRegions::Clean;
    }
    for _ in 0..2 {
        let added: Vec<Rect<f32>> = p_blurs
            .iter()
            .chain(n_blurs.iter())
            .filter_map(|&(r, pad)| intersect(expand(r, pad), vp))
            .filter(|&exp| dirty.iter().any(|&d| overlaps(d, exp, 0.0)))
            .collect();
        if added.is_empty() {
            break;
        }
        dirty.extend(added);
    }

    let merged = merge_rects(dirty, vp);
    if merged.is_empty() {
        DirtyRegions::Clean
    } else if merged.len() > max_rects {
        DirtyRegions::FullFrame
    } else {
        DirtyRegions::Regions(merged)
    }
}
