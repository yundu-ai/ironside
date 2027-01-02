//! Lightweight SVG `d` path parser and terminal rasterizer for [`super::render_vector_graphic`].

use ironside_core::style::{Color, TextModifiers};

use crate::cell::{CellBuffer, CellRect};

use super::ViewMapper;
use super::shapes::{draw_polyline, put_glyph};

pub(super) fn draw_svg_path(
    buffer: &mut CellBuffer,
    mapper: &ViewMapper,
    d: &str,
    color: Color,
    modifiers: TextModifiers,
    clip: CellRect,
) {
    let has_arc = d.contains('A') || d.contains('a');
    for subpath in parse_svg_subpaths(d) {
        if has_arc {
            for [x, y] in subpath {
                put_glyph(
                    buffer,
                    mapper.map_x(x),
                    mapper.map_y(y),
                    '●',
                    color,
                    modifiers,
                    clip,
                );
            }
        } else {
            draw_polyline(buffer, mapper, &subpath, color, modifiers, clip);
        }
    }
}

pub(super) fn parse_svg_subpaths(d: &str) -> Vec<Vec<[f32; 2]>> {
    let mut subpaths: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut current: Vec<[f32; 2]> = Vec::new();
    let mut tokens = tokenize_svg_path(d).into_iter().peekable();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    let mut cmd = '\0';

    while let Some(tok) = tokens.peek() {
        if tok.len() == 1 && tok.as_bytes()[0].is_ascii_alphabetic() {
            let Some(next_cmd) = tokens.next().and_then(|t| t.chars().next()) else {
                break;
            };
            cmd = next_cmd;
        } else if cmd == '\0' {
            tokens.next();
            continue;
        }

        let next_f = |it: &mut std::iter::Peekable<std::vec::IntoIter<String>>| -> Option<f32> {
            it.next().and_then(|s| s.parse::<f32>().ok())
        };

        match cmd {
            'M' | 'm' => {
                let (Some(x), Some(y)) = (next_f(&mut tokens), next_f(&mut tokens)) else {
                    break;
                };
                if !current.is_empty() {
                    subpaths.push(std::mem::take(&mut current));
                }
                if cmd == 'm' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                sx = cx;
                sy = cy;
                current.push([cx, cy]);
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let (Some(x), Some(y)) = (next_f(&mut tokens), next_f(&mut tokens)) else {
                    break;
                };
                if cmd == 'l' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                current.push([cx, cy]);
            }
            'H' | 'h' => {
                let Some(x) = next_f(&mut tokens) else { break };
                cx = if cmd == 'h' { cx + x } else { x };
                current.push([cx, cy]);
            }
            'V' | 'v' => {
                let Some(y) = next_f(&mut tokens) else { break };
                cy = if cmd == 'v' { cy + y } else { y };
                current.push([cx, cy]);
            }
            'A' | 'a' => {
                let (Some(rx), Some(ry), Some(_rot), Some(large), Some(sweep), Some(ex), Some(ey)) = (
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                ) else {
                    break;
                };
                let (nx, ny) = if cmd == 'a' {
                    (cx + ex, cy + ey)
                } else {
                    (ex, ey)
                };
                sample_arc(
                    &mut current,
                    (cx, cy),
                    (nx, ny),
                    rx.abs(),
                    ry.abs(),
                    large > 0.5,
                    sweep > 0.5,
                );
                cx = nx;
                cy = ny;
            }
            'Q' | 'q' => {
                let (Some(_), Some(_), Some(x), Some(y)) = (
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                ) else {
                    break;
                };
                if cmd == 'q' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                current.push([cx, cy]);
            }
            'C' | 'c' => {
                let (Some(_), Some(_), Some(_), Some(_), Some(x), Some(y)) = (
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                    next_f(&mut tokens),
                ) else {
                    break;
                };
                if cmd == 'c' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                current.push([cx, cy]);
            }
            'Z' | 'z' => {
                current.push([sx, sy]);
                cx = sx;
                cy = sy;
                cmd = '\0';
            }
            _ => {
                tokens.next();
            }
        }
    }
    if !current.is_empty() {
        subpaths.push(current);
    }
    subpaths
}

fn sample_arc(
    out: &mut Vec<[f32; 2]>,
    (x1, y1): (f32, f32),
    (x2, y2): (f32, f32),
    rx: f32,
    ry: f32,
    large_arc: bool,
    sweep: bool,
) {
    if rx < 1e-4 || ry < 1e-4 {
        out.push([x2, y2]);
        return;
    }
    let (mx, my) = ((x1 - x2) * 0.5, (y1 - y2) * 0.5);
    let d2 = (mx * mx) / (rx * rx) + (my * my) / (ry * ry);
    let scale = if d2 > 1.0 { d2.sqrt() } else { 1.0 };
    let (rx, ry) = (rx * scale, ry * scale);
    let num = (rx * rx * ry * ry - rx * rx * my * my - ry * ry * mx * mx).max(0.0);
    let den = (rx * rx * my * my + ry * ry * mx * mx).max(1e-6);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let k = sign * (num / den).sqrt();
    let cx = k * (rx * my / ry) + (x1 + x2) * 0.5;
    let cy = k * (-ry * mx / rx) + (y1 + y2) * 0.5;
    let start_a = ((y1 - cy) / ry).atan2((x1 - cx) / rx);
    let end_a = ((y2 - cy) / ry).atan2((x2 - cx) / rx);
    let mut delta = end_a - start_a;
    if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    } else if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    }
    let steps = 20;
    for i in 1..=steps {
        let a = start_a + delta * (i as f32 / steps as f32);
        out.push([cx + rx * a.cos(), cy + ry * a.sin()]);
    }
}

fn tokenize_svg_path(d: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev = '\0';
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() && !(matches!(ch, 'e' | 'E') && !cur.is_empty()) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(ch.to_string());
        } else if ch.is_ascii_whitespace() || ch == ',' {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else if matches!(ch, '-' | '+') && !cur.is_empty() && !matches!(prev, 'e' | 'E') {
            out.push(std::mem::take(&mut cur));
            cur.push(ch);
        } else {
            cur.push(ch);
        }
        prev = ch;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
