//! Deterministic 128-bit dual FNV hashing for vector primitive segments and `DrawCall::Path`.

use ironside_core::scene::PathOp;
use ironside_core::semantic::VectorPrimitive;
use ironside_core::style::Color;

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

pub(super) fn hash_primitives_segment(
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

pub(super) fn hash_draw_call_path(
    ops: &[PathOp],
    fill_color: Option<Color>,
    stroke_color: Color,
    stroke_width: f32,
    scale: f32,
) -> (u64, u64) {
    let mut h = DualFnvHasher::new(2);
    h.write_opt_color(fill_color.filter(|c| c.a > 0));
    h.write_bytes(&[
        stroke_color.r,
        stroke_color.g,
        stroke_color.b,
        stroke_color.a,
    ]);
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
