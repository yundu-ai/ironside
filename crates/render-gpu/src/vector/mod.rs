pub(crate) mod path_parse;
pub(crate) mod rasterize;
mod shapes;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use ironside_core::geometry::Rect;
use ironside_core::scene::{ImageId, PathOp};
use ironside_core::semantic::VectorPrimitive;
use ironside_core::style::Color;

use crate::image::{ImagePipelineState, VECTOR_CACHE_ID_BIT};

use self::rasterize::{ViewBoxMapping, rasterize_draw_call_path, rasterize_primitives_segment};

const DEFAULT_MAX_VECTOR_ENTRIES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct VectorCacheKey {
    hash_lo: u64,
    hash_hi: u64,
    phys_w: u32,
    phys_h: u32,
}

#[derive(Debug, Clone, Copy)]
struct VectorCacheEntry {
    image_id: ImageId,
    logical_rect: Rect<f32>,
    last_used: u64,
}

pub(crate) struct VectorRasterizer {
    entries: HashMap<VectorCacheKey, VectorCacheEntry>,
    max_entries: usize,
    next_seq: u64,
    clock: u64,
}

impl VectorRasterizer {
    pub(crate) fn new() -> Self {
        Self::with_capacity(DEFAULT_MAX_VECTOR_ENTRIES)
    }

    pub(crate) fn with_capacity(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries,
            next_seq: 1,
            clock: 0,
        }
    }

    pub(crate) fn get_or_rasterize_segment(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image_state: &mut ImagePipelineState,
        primitives: &[VectorPrimitive],
        mapping: &ViewBoxMapping,
        current_color: Color,
    ) -> Option<ImageId> {
        let (hash_lo, hash_hi) =
            hash_primitives_segment(primitives, mapping.view_box, current_color);
        let key = VectorCacheKey {
            hash_lo,
            hash_hi,
            phys_w: mapping.phys_w,
            phys_h: mapping.phys_h,
        };

        if let Some(id) = self.lookup_live(key, image_state) {
            return Some(id);
        }

        let pixmap = rasterize_primitives_segment(primitives, mapping, current_color)?;
        let id = self.allocate_id();
        let evicted = image_state
            .upload_rgba(
                device,
                queue,
                id,
                pixmap.width(),
                pixmap.height(),
                pixmap.data(),
                true,
            )
            .ok()?;
        self.prune_evicted(&evicted);
        self.insert_entry(key, id, mapping.fitted_logical_rect, image_state);
        Some(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_or_rasterize_path(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image_state: &mut ImagePipelineState,
        ops: &[PathOp],
        color: Color,
        stroke_width: f32,
        scale: f32,
        target_w: u32,
        target_h: u32,
    ) -> Option<(Rect<f32>, ImageId)> {
        let (hash_lo, hash_hi) = hash_draw_call_path(ops, color, stroke_width, scale);
        let key = VectorCacheKey {
            hash_lo,
            hash_hi,
            phys_w: target_w,
            phys_h: target_h,
        };

        if let Some(entry) = self.lookup_entry_live(key, image_state) {
            return Some((entry.logical_rect, entry.image_id));
        }

        let (logical_rect, pixmap) =
            rasterize_draw_call_path(ops, color, stroke_width, scale, target_w, target_h)?;
        let id = self.allocate_id();
        let evicted = image_state
            .upload_rgba(
                device,
                queue,
                id,
                pixmap.width(),
                pixmap.height(),
                pixmap.data(),
                true,
            )
            .ok()?;
        self.prune_evicted(&evicted);
        self.insert_entry(key, id, logical_rect, image_state);
        Some((logical_rect, id))
    }

    fn lookup_live(
        &mut self,
        key: VectorCacheKey,
        image_state: &ImagePipelineState,
    ) -> Option<ImageId> {
        self.lookup_entry_live(key, image_state).map(|e| e.image_id)
    }

    fn lookup_entry_live(
        &mut self,
        key: VectorCacheKey,
        image_state: &ImagePipelineState,
    ) -> Option<VectorCacheEntry> {
        let image_id = self.entries.get(&key)?.image_id;
        if !image_state.contains(image_id) {
            self.entries.remove(&key);
            return None;
        }
        let tick = self.next_tick();
        let entry = self.entries.get_mut(&key)?;
        entry.last_used = tick;
        Some(*entry)
    }

    fn insert_entry(
        &mut self,
        key: VectorCacheKey,
        image_id: ImageId,
        logical_rect: Rect<f32>,
        image_state: &mut ImagePipelineState,
    ) {
        if self.max_entries == 0 {
            return;
        }
        while self.entries.len() >= self.max_entries {
            let Some((&oldest_key, &oldest_entry)) =
                self.entries.iter().min_by_key(|(_, entry)| entry.last_used)
            else {
                break;
            };
            self.entries.remove(&oldest_key);
            image_state.remove(oldest_entry.image_id);
        }
        let tick = self.next_tick();
        self.entries.insert(
            key,
            VectorCacheEntry {
                image_id,
                logical_rect,
                last_used: tick,
            },
        );
    }

    fn prune_evicted(&mut self, evicted: &[ImageId]) {
        if evicted.is_empty() {
            return;
        }
        self.entries
            .retain(|_, entry| !evicted.contains(&entry.image_id));
    }

    fn allocate_id(&mut self) -> ImageId {
        let seq = self.next_seq & !VECTOR_CACHE_ID_BIT;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        ImageId(seq | VECTOR_CACHE_ID_BIT)
    }

    fn next_tick(&mut self) -> u64 {
        self.clock = self.clock.wrapping_add(1);
        self.clock
    }
}

struct DualFnvHasher {
    h1: u64,
    h2: u64,
}

impl DualFnvHasher {
    fn new(domain: u8) -> Self {
        let mut s = Self {
            h1: 0xcbf2_9ce4_8422_2325,
            h2: 0xaf63_dc4c_8601_ec8c,
        };
        s.write_u8(domain);
        s
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.h1 ^= u64::from(b);
            self.h1 = self.h1.wrapping_mul(0x0000_0100_0000_01b3);
            self.h2 = self.h2.wrapping_mul(0x517c_c1b7_2722_0a95) ^ u64::from(b);
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    fn write_f32(&mut self, v: f32) {
        let normalized = if v == 0.0 { 0.0f32 } else { v };
        self.write_bytes(&normalized.to_bits().to_le_bytes());
    }

    fn write_opt_color(&mut self, c: Option<Color>) {
        match c {
            Some(c) => {
                self.write_u8(1);
                self.write_bytes(&[c.r, c.g, c.b, c.a]);
            }
            None => self.write_u8(0),
        }
    }

    fn write_opt_f32(&mut self, v: Option<f32>) {
        match v {
            Some(f) => {
                self.write_u8(1);
                self.write_f32(f);
            }
            None => self.write_u8(0),
        }
    }

    fn finish(self) -> (u64, u64) {
        (self.h1, self.h2)
    }
}

fn hash_primitives_segment(
    primitives: &[VectorPrimitive],
    view_box: [f32; 4],
    current_color: Color,
) -> (u64, u64) {
    let mut h = DualFnvHasher::new(1);
    h.write_bytes(&[
        current_color.r,
        current_color.g,
        current_color.b,
        current_color.a,
    ]);
    for v in view_box {
        h.write_f32(v);
    }
    for prim in primitives {
        match prim {
            VectorPrimitive::Rect {
                x,
                y,
                width,
                height,
                rx,
                ry,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                h.write_u8(1);
                h.write_f32(*x);
                h.write_f32(*y);
                h.write_f32(*width);
                h.write_f32(*height);
                h.write_opt_f32(*rx);
                h.write_opt_f32(*ry);
                h.write_opt_color(fill.map(|c| c.resolve(current_color)));
                h.write_opt_color(stroke.map(|c| c.resolve(current_color)));
                h.write_opt_f32(*stroke_width);
                h.write_u8(stroke_linecap.map_or(0, |c| c as u8 + 1));
                h.write_u8(stroke_linejoin.map_or(0, |j| j as u8 + 1));
            }
            VectorPrimitive::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                h.write_u8(2);
                h.write_f32(*cx);
                h.write_f32(*cy);
                h.write_f32(*r);
                h.write_opt_color(fill.map(|c| c.resolve(current_color)));
                h.write_opt_color(stroke.map(|c| c.resolve(current_color)));
                h.write_opt_f32(*stroke_width);
                h.write_u8(stroke_linecap.map_or(0, |c| c as u8 + 1));
                h.write_u8(stroke_linejoin.map_or(0, |j| j as u8 + 1));
            }
            VectorPrimitive::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                h.write_u8(6);
                h.write_f32(*cx);
                h.write_f32(*cy);
                h.write_f32(*rx);
                h.write_f32(*ry);
                h.write_opt_color(fill.map(|c| c.resolve(current_color)));
                h.write_opt_color(stroke.map(|c| c.resolve(current_color)));
                h.write_opt_f32(*stroke_width);
                h.write_u8(stroke_linecap.map_or(0, |c| c as u8 + 1));
                h.write_u8(stroke_linejoin.map_or(0, |j| j as u8 + 1));
            }
            VectorPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                h.write_u8(3);
                h.write_f32(*x1);
                h.write_f32(*y1);
                h.write_f32(*x2);
                h.write_f32(*y2);
                h.write_opt_color(stroke.map(|c| c.resolve(current_color)));
                h.write_opt_f32(*stroke_width);
                h.write_u8(stroke_linecap.map_or(0, |c| c as u8 + 1));
                h.write_u8(stroke_linejoin.map_or(0, |j| j as u8 + 1));
            }
            VectorPrimitive::Polyline {
                points,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            }
            | VectorPrimitive::Polygon {
                points,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                h.write_u8(if matches!(prim, VectorPrimitive::Polyline { .. }) {
                    7
                } else {
                    8
                });
                h.write_bytes(&(points.len() as u64).to_le_bytes());
                for [px, py] in points {
                    h.write_f32(*px);
                    h.write_f32(*py);
                }
                h.write_opt_color(fill.map(|c| c.resolve(current_color)));
                h.write_opt_color(stroke.map(|c| c.resolve(current_color)));
                h.write_opt_f32(*stroke_width);
                h.write_u8(stroke_linecap.map_or(0, |c| c as u8 + 1));
                h.write_u8(stroke_linejoin.map_or(0, |j| j as u8 + 1));
            }
            VectorPrimitive::Path {
                d,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                h.write_u8(4);
                h.write_bytes(&(d.len() as u64).to_le_bytes());
                h.write_bytes(d.as_bytes());
                h.write_opt_color(fill.map(|c| c.resolve(current_color)));
                h.write_opt_color(stroke.map(|c| c.resolve(current_color)));
                h.write_opt_f32(*stroke_width);
                h.write_u8(stroke_linecap.map_or(0, |c| c as u8 + 1));
                h.write_u8(stroke_linejoin.map_or(0, |j| j as u8 + 1));
            }
            VectorPrimitive::Text { .. } => h.write_u8(5),
        }
    }
    h.finish()
}

fn hash_draw_call_path(ops: &[PathOp], color: Color, stroke_width: f32, scale: f32) -> (u64, u64) {
    let mut h = DualFnvHasher::new(2);
    h.write_bytes(&[color.r, color.g, color.b, color.a]);
    h.write_f32(stroke_width);
    h.write_f32(scale);
    for op in ops {
        match *op {
            PathOp::MoveTo(p) => {
                h.write_u8(1);
                h.write_f32(p.x);
                h.write_f32(p.y);
            }
            PathOp::LineTo(p) => {
                h.write_u8(2);
                h.write_f32(p.x);
                h.write_f32(p.y);
            }
            PathOp::QuadraticCurveTo { control, end } => {
                h.write_u8(3);
                h.write_f32(control.x);
                h.write_f32(control.y);
                h.write_f32(end.x);
                h.write_f32(end.y);
            }
            PathOp::CubicCurveTo {
                control1,
                control2,
                end,
            } => {
                h.write_u8(4);
                h.write_f32(control1.x);
                h.write_f32(control1.y);
                h.write_f32(control2.x);
                h.write_f32(control2.y);
                h.write_f32(end.x);
                h.write_f32(end.y);
            }
            PathOp::ClosePath => h.write_u8(5),
        }
    }
    h.finish()
}
