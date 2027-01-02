use std::sync::Arc;

use ironside_core::geometry::{Point, Rect, Transform};
use ironside_core::render::Renderer;
use ironside_core::scene::{Clip, DrawCall, RenderScene, SceneCursor};
use ironside_core::semantic::{
    StrokeLineCap, StrokeLineJoin, VectorColor, VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::{Border, BorderStyle, CaretShape, Color, LinearGradient, TextModifiers};
use ironside_engine::layout::TextMeasurer;
use ironside_render_terminal::{
    ANSI_BSU, ANSI_ESU, ANSI_RESET, TerminalColorMode, TerminalRenderer, TerminalTextMeasurer,
};

mod part_1;
mod part_2;

fn strip_ansi_csi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for esc_ch in chars.by_ref() {
                if esc_ch.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}
