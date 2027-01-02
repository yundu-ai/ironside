//! Zero-dependency SVG path `d` command parser producing [`PathOp`] segments (including arcs).

use std::f32::consts::{FRAC_PI_2, PI};

use ironside_core::geometry::Point;
use ironside_core::scene::PathOp;

/// Parses an SVG `d` attribute string into mapped [`PathOp`] commands (`M/m`, `L/l`, `H/h`,
/// `V/v`, `C/c`, `S/s`, `Q/q`, `T/t`, `A/a`, `Z/z`).
pub(super) fn parse_svg_path_d<M>(d: &str, map_pt: &M) -> Vec<PathOp>
where
    M: Fn(f32, f32) -> Point<f32>,
{
    let mut sc = SvgPathScanner::new(d);
    let mut ops = Vec::new();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    let mut last_cubic: Option<(f32, f32)> = None;
    let mut last_quad: Option<(f32, f32)> = None;
    let mut cmd = b'\0';

    while sc.skip_ws_and_commas() {
        if let Some(c) = sc.peek_command() {
            cmd = c;
            sc.advance();
        } else if cmd == b'\0' {
            break;
        }
        match cmd {
            b'M' | b'm' => {
                let (Some(x), Some(y)) = (sc.next_f32(), sc.next_f32()) else {
                    break;
                };
                (cx, cy) = if cmd == b'M' {
                    (x, y)
                } else {
                    (cx + x, cy + y)
                };
                (sx, sy) = (cx, cy);
                ops.push(PathOp::MoveTo(map_pt(cx, cy)));
                (last_cubic, last_quad) = (None, None);
                cmd = if cmd == b'M' { b'L' } else { b'l' };
            }
            b'L' | b'l' => {
                let (Some(x), Some(y)) = (sc.next_f32(), sc.next_f32()) else {
                    break;
                };
                (cx, cy) = if cmd == b'L' {
                    (x, y)
                } else {
                    (cx + x, cy + y)
                };
                ops.push(PathOp::LineTo(map_pt(cx, cy)));
                (last_cubic, last_quad) = (None, None);
            }
            b'H' | b'h' => {
                let Some(x) = sc.next_f32() else { break };
                cx = if cmd == b'H' { x } else { cx + x };
                ops.push(PathOp::LineTo(map_pt(cx, cy)));
                (last_cubic, last_quad) = (None, None);
            }
            b'V' | b'v' => {
                let Some(y) = sc.next_f32() else { break };
                cy = if cmd == b'V' { y } else { cy + y };
                ops.push(PathOp::LineTo(map_pt(cx, cy)));
                (last_cubic, last_quad) = (None, None);
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    sc.next_f32(),
                    sc.next_f32(),
                    sc.next_f32(),
                    sc.next_f32(),
                    sc.next_f32(),
                    sc.next_f32(),
                ) else {
                    break;
                };
                let (c1, c2, end) = if cmd == b'C' {
                    ((x1, y1), (x2, y2), (x, y))
                } else {
                    ((cx + x1, cy + y1), (cx + x2, cy + y2), (cx + x, cy + y))
                };
                ops.push(PathOp::CubicCurveTo {
                    control1: map_pt(c1.0, c1.1),
                    control2: map_pt(c2.0, c2.1),
                    end: map_pt(end.0, end.1),
                });
                (last_cubic, last_quad, cx, cy) = (Some(c2), None, end.0, end.1);
            }
            b'S' | b's' => {
                let (Some(x2), Some(y2), Some(x), Some(y)) =
                    (sc.next_f32(), sc.next_f32(), sc.next_f32(), sc.next_f32())
                else {
                    break;
                };
                let c1 = last_cubic
                    .map(|(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    .unwrap_or((cx, cy));
                let (c2, end) = if cmd == b'S' {
                    ((x2, y2), (x, y))
                } else {
                    ((cx + x2, cy + y2), (cx + x, cy + y))
                };
                ops.push(PathOp::CubicCurveTo {
                    control1: map_pt(c1.0, c1.1),
                    control2: map_pt(c2.0, c2.1),
                    end: map_pt(end.0, end.1),
                });
                (last_cubic, last_quad, cx, cy) = (Some(c2), None, end.0, end.1);
            }
            b'Q' | b'q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) =
                    (sc.next_f32(), sc.next_f32(), sc.next_f32(), sc.next_f32())
                else {
                    break;
                };
                let (q, end) = if cmd == b'Q' {
                    ((x1, y1), (x, y))
                } else {
                    ((cx + x1, cy + y1), (cx + x, cy + y))
                };
                ops.push(PathOp::QuadraticCurveTo {
                    control: map_pt(q.0, q.1),
                    end: map_pt(end.0, end.1),
                });
                (last_cubic, last_quad, cx, cy) = (None, Some(q), end.0, end.1);
            }
            b'T' | b't' => {
                let (Some(x), Some(y)) = (sc.next_f32(), sc.next_f32()) else {
                    break;
                };
                let q = last_quad
                    .map(|(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    .unwrap_or((cx, cy));
                let end = if cmd == b'T' {
                    (x, y)
                } else {
                    (cx + x, cy + y)
                };
                ops.push(PathOp::QuadraticCurveTo {
                    control: map_pt(q.0, q.1),
                    end: map_pt(end.0, end.1),
                });
                (last_cubic, last_quad, cx, cy) = (None, Some(q), end.0, end.1);
            }
            b'A' | b'a' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    sc.next_f32(),
                    sc.next_f32(),
                    sc.next_f32(),
                    sc.next_flag(),
                    sc.next_flag(),
                    sc.next_f32(),
                    sc.next_f32(),
                ) else {
                    break;
                };
                let end = if cmd == b'A' {
                    (x, y)
                } else {
                    (cx + x, cy + y)
                };
                append_arc_cubics(&mut ops, (cx, cy), end, rx, ry, rot, large, sweep, map_pt);
                (last_cubic, last_quad, cx, cy) = (None, None, end.0, end.1);
            }
            b'Z' | b'z' => {
                ops.push(PathOp::ClosePath);
                (cx, cy, last_cubic, last_quad, cmd) = (sx, sy, None, None, b'\0');
            }
            _ => break,
        }
    }
    ops
}

#[allow(clippy::too_many_arguments)]
fn append_arc_cubics<M>(
    ops: &mut Vec<PathOp>,
    (x1, y1): (f32, f32),
    (x2, y2): (f32, f32),
    rx_in: f32,
    ry_in: f32,
    x_rot_deg: f32,
    large_arc: bool,
    sweep: bool,
    map_pt: &M,
) where
    M: Fn(f32, f32) -> Point<f32>,
{
    let (mut rx, mut ry) = (rx_in.abs(), ry_in.abs());
    if rx < 1e-4 || ry < 1e-4 || ((x1 - x2).abs() < 1e-4 && (y1 - y2).abs() < 1e-4) {
        ops.push(PathOp::LineTo(map_pt(x2, y2)));
        return;
    }
    let (sin_p, cos_p) = x_rot_deg.to_radians().sin_cos();
    let (dx2, dy2) = ((x1 - x2) * 0.5, (y1 - y2) * 0.5);
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
    let den = (rx * rx * y1p * y1p + ry * ry * x1p * x1p).max(1e-6);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);
    let cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5;

    let theta1 = vec_angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut dtheta = vec_angle(
        (x1p - cxp) / rx,
        (y1p - cyp) / ry,
        (-x1p - cxp) / rx,
        (-y1p - cyp) / ry,
    );
    if !sweep && dtheta > 0.0 {
        dtheta -= 2.0 * PI;
    } else if sweep && dtheta < 0.0 {
        dtheta += 2.0 * PI;
    }

    let segs = (dtheta.abs() / FRAC_PI_2).ceil().clamp(1.0, 8.0) as usize;
    let step = dtheta / segs as f32;
    let alpha = (4.0 / 3.0) * (step * 0.25).tan();
    for i in 0..segs {
        let t0 = theta1 + step * i as f32;
        let t1 = t0 + step;
        let (s0, c0) = t0.sin_cos();
        let (s1, c1) = t1.sin_cos();
        let p = |ux: f32, uy: f32| -> Point<f32> {
            let (ex, ey) = (rx * ux, ry * uy);
            map_pt(cx + cos_p * ex - sin_p * ey, cy + sin_p * ex + cos_p * ey)
        };
        ops.push(PathOp::CubicCurveTo {
            control1: p(c0 - alpha * s0, s0 + alpha * c0),
            control2: p(c1 + alpha * s1, s1 - alpha * c1),
            end: p(c1, s1),
        });
    }
}

fn vec_angle(ux: f32, uy: f32, vx: f32, vy: f32) -> f32 {
    let dot = ux * vx + uy * vy;
    let len = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
    let cos_v = if len > 1e-6 {
        (dot / len).clamp(-1.0, 1.0)
    } else {
        1.0
    };
    let ang = cos_v.acos();
    if ux * vy - uy * vx < 0.0 { -ang } else { ang }
}

struct SvgPathScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> SvgPathScanner<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_and_commas(&mut self) -> bool {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r' | b',')
        {
            self.pos += 1;
        }
        self.pos < self.bytes.len()
    }

    fn peek_command(&self) -> Option<u8> {
        self.bytes
            .get(self.pos)
            .copied()
            .filter(u8::is_ascii_alphabetic)
    }

    fn advance(&mut self) {
        self.pos = (self.pos + 1).min(self.bytes.len());
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_ws_and_commas();
        let b = *self.bytes.get(self.pos)?;
        if b == b'0' || b == b'1' {
            self.pos += 1;
            Some(b == b'1')
        } else {
            None
        }
    }

    fn next_f32(&mut self) -> Option<f32> {
        self.skip_ws_and_commas();
        let start = self.pos;
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let (mut seen_dot, mut seen_digit) = (false, false);
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() {
                seen_digit = true;
                self.pos += 1;
            } else if b == b'.' && !seen_dot {
                seen_dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if !seen_digit {
            self.pos = start;
            return None;
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            let exp_start = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let dig_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == dig_start {
                self.pos = exp_start;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f32>()
            .ok()
    }
}
