//! Guarded IME range-replacement, selection sync, select-all dispatch, and glyph-accurate
//! viewport geometry extraction for GPU-drawn text inputs (ADR-0050 / ADR-0054).

use ironside_core::component::Modifiers as KeyModifiers;
use ironside_core::text::{
    DEFAULT_LAYOUT_FONT_SIZE, DEFAULT_LINE_HEIGHT_RATIO, ParagraphSpec, TextLayoutAffinity,
    WrapMode, active_text_layout_engine, next_grapheme_boundary, utf16_offset_to_byte_offset,
};
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_engine::runtime::Key;
use serde::{Deserialize, Serialize};

use crate::app_controller::{AppController, ImeSnapshot, ImeTextContextDto};

use super::super::IronsideAppHandle;

/// Viewport-space bounding box of a single grapheme cluster within the active IME text window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct ImeGlyphRectDto {
    pub utf16_start: usize,
    pub utf16_end: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum ImeControlEvent {
    ImeReplaceRange {
        start_utf16: usize,
        end_utf16: usize,
        text: String,
        #[serde(default)]
        mount_instance_id: u64,
        #[serde(default)]
        event_sequence: u64,
    },
    ImeSetSelection {
        start_utf16: usize,
        end_utf16: usize,
        #[serde(default)]
        mount_instance_id: u64,
        #[serde(default)]
        event_sequence: u64,
    },
    ImeSelectAll {
        #[serde(default)]
        mount_instance_id: u64,
        #[serde(default)]
        event_sequence: u64,
    },
}

impl ImeControlEvent {
    const fn guard_fields(&self) -> (u64, u64) {
        match self {
            Self::ImeReplaceRange {
                mount_instance_id,
                event_sequence,
                ..
            }
            | Self::ImeSetSelection {
                mount_instance_id,
                event_sequence,
                ..
            }
            | Self::ImeSelectAll {
                mount_instance_id,
                event_sequence,
            } => (*mount_instance_id, *event_sequence),
        }
    }
}

/// Attempts to parse and execute an `ime_*` control-plane command routed through
/// `ironside_app_dispatch_native_control_event_json` (keeping the 58-symbol C-FFI unchanged).
///
/// Returns `None` when `json` is not an `ime_*` command so standard `NativeControlEvent`
/// dispatch proceeds undisturbed.
pub(in crate::mobile_bridge) fn try_dispatch_ime_control_event(
    handle: &mut IronsideAppHandle,
    json: &str,
) -> Option<i32> {
    if !json.contains("\"ime_") {
        return None;
    }
    let Ok(cmd) = serde_json::from_str::<ImeControlEvent>(json) else {
        return None;
    };

    let current_focused = handle.controller.ime_snapshot().map(|snap| snap.widget_id);
    let (mount_id, seq) = cmd.guard_fields();
    if !handle
        .ime_guard
        .borrow_mut()
        .validate_inbound(current_focused, mount_id, seq)
        .is_accepted()
    {
        return Some(0);
    }

    let handled = match cmd {
        ImeControlEvent::ImeReplaceRange {
            start_utf16,
            end_utf16,
            text,
            ..
        } => apply_replace_utf16_range(&mut handle.controller, start_utf16, end_utf16, &text),
        ImeControlEvent::ImeSetSelection {
            start_utf16,
            end_utf16,
            ..
        } => apply_set_selection_utf16(&mut handle.controller, start_utf16, end_utf16),
        ImeControlEvent::ImeSelectAll { .. } => apply_select_all(&mut handle.controller),
    };
    Some(i32::from(handled))
}

fn apply_replace_utf16_range(
    controller: &mut AppController,
    start_utf16: usize,
    end_utf16: usize,
    replacement: &str,
) -> bool {
    // Clear any in-flight IME composition so offsets address committed document text only.
    if controller
        .ime_snapshot()
        .is_some_and(|s| !s.composing_text.is_empty())
    {
        let _ = controller.on_ime_preedit("", None);
    }
    let Some(snap) = controller.ime_snapshot() else {
        return false;
    };
    let full = snap.full_text();
    let (u0, u1) = if start_utf16 <= end_utf16 {
        (start_utf16, end_utf16)
    } else {
        (end_utf16, start_utf16)
    };
    let b0 = utf16_offset_to_byte_offset(&full, u0);
    let b1 = utf16_offset_to_byte_offset(&full, u1);
    if !select_byte_range_via_keys(controller, &full, b0, b1) {
        return false;
    }

    if replacement.is_empty() {
        if b1 > b0 {
            let _ = controller.handle_backspace();
        }
        return true;
    }
    if replacement == "\n" || replacement == "\r" {
        let shift = KeyModifiers {
            shift: true,
            ..KeyModifiers::default()
        };
        if !controller.on_key(Key::Enter, shift) {
            let _ = controller.handle_submit();
        }
        return true;
    }
    let _ = controller.on_text_input(replacement);
    true
}

fn apply_set_selection_utf16(
    controller: &mut AppController,
    start_utf16: usize,
    end_utf16: usize,
) -> bool {
    let Some(snap) = controller.ime_snapshot() else {
        return false;
    };
    let full = snap.full_text();
    let (u0, u1) = if start_utf16 <= end_utf16 {
        (start_utf16, end_utf16)
    } else {
        (end_utf16, start_utf16)
    };
    let b0 = utf16_offset_to_byte_offset(&full, u0);
    let b1 = utf16_offset_to_byte_offset(&full, u1);
    select_byte_range_via_keys(controller, &full, b0, b1)
}

fn apply_select_all(controller: &mut AppController) -> bool {
    let Some(snap) = controller.ime_snapshot() else {
        return false;
    };
    let full = snap.full_text();
    let total_u16 = full.encode_utf16().count();
    if total_u16 == 0 {
        return true;
    }

    // Prefer native EditCommand::SelectAll (Cmd+A on macOS, Ctrl+A elsewhere).
    let primary = if cfg!(target_os = "macos") {
        KeyModifiers {
            meta: true,
            ..KeyModifiers::default()
        }
    } else {
        KeyModifiers {
            ctrl: true,
            ..KeyModifiers::default()
        }
    };
    let _ = controller.on_key(Key::Character("a".to_string()), primary);

    if controller
        .ime_snapshot()
        .is_some_and(|after| after.selection_utf16_range() == (0, total_u16))
    {
        return true;
    }
    // Fallback for controls that do not bind Cmd/Ctrl+A (e.g. SemanticTextInput).
    select_byte_range_via_keys(controller, &full, 0, full.len())
}

fn select_byte_range_via_keys(
    controller: &mut AppController,
    full: &str,
    target_start_byte: usize,
    target_end_byte: usize,
) -> bool {
    let Some(mut snap) = controller.ime_snapshot() else {
        return false;
    };
    let none = KeyModifiers::default();
    let shift = KeyModifiers {
        shift: true,
        ..none
    };

    // Collapse any existing non-empty selection first so caret movement is deterministic.
    let (sel_s, sel_e) = snap.selection_utf16_range();
    if sel_s != sel_e {
        let _ = controller.on_key(Key::ArrowLeft, none);
        snap = match controller.ime_snapshot() {
            Some(s) => s,
            None => return false,
        };
    }

    let boundaries = grapheme_boundaries(full);
    let cur_idx = nearest_boundary_index(&boundaries, snap.text_before.len());
    let start_idx = nearest_boundary_index(&boundaries, target_start_byte);
    let end_idx = nearest_boundary_index(&boundaries, target_end_byte).max(start_idx);

    if start_idx < cur_idx {
        for _ in 0..(cur_idx - start_idx) {
            let _ = controller.on_key(Key::ArrowLeft, none);
        }
    } else if start_idx > cur_idx {
        for _ in 0..(start_idx - cur_idx) {
            let _ = controller.on_key(Key::ArrowRight, none);
        }
    }

    for _ in 0..(end_idx - start_idx) {
        let _ = controller.on_key(Key::ArrowRight, shift);
    }
    true
}

fn grapheme_boundaries(text: &str) -> Vec<usize> {
    let mut out = vec![0usize];
    let mut pos = 0usize;
    while pos < text.len() {
        let next = next_grapheme_boundary(text, pos);
        if next <= pos {
            break;
        }
        out.push(next);
        pos = next;
    }
    out
}

fn nearest_boundary_index(boundaries: &[usize], byte_offset: usize) -> usize {
    match boundaries.binary_search(&byte_offset) {
        Ok(idx) => idx,
        Err(ins) => {
            if ins == 0 {
                0
            } else if ins >= boundaries.len() {
                boundaries.len() - 1
            } else if byte_offset - boundaries[ins - 1] <= boundaries[ins] - byte_offset {
                ins - 1
            } else {
                ins
            }
        }
    }
}

/// Computes viewport-space grapheme bounding boxes for `dto.text_before + dto.text_after`,
/// anchored to `snap.caret_rect` so scroll, padding, prompt width, and safe-area offsets match
/// the rendered caret with sub-pixel accuracy.
pub(super) fn build_window_glyph_rects(
    controller: &AppController,
    snap: &ImeSnapshot,
    dto: &ImeTextContextDto,
) -> Vec<ImeGlyphRectDto> {
    let mut window_text = String::with_capacity(dto.text_before.len() + dto.text_after.len());
    window_text.push_str(&dto.text_before);
    window_text.push_str(&dto.text_after);
    if window_text.is_empty() {
        return Vec::new();
    }

    let font_size = controller
        .app()
        .and_then(|app| app.runtime().widget_tree())
        .and_then(|tree| find_font_size(tree, snap.widget_id))
        .unwrap_or(DEFAULT_LAYOUT_FONT_SIZE);

    let spec = ParagraphSpec::plain(&window_text, font_size)
        .line_height_ratio(DEFAULT_LINE_HEIGHT_RATIO)
        .wrap(WrapMode::None);
    let para = active_text_layout_engine().layout_paragraph(&spec);

    let local_caret = para
        .caret_rect(dto.text_before.len(), TextLayoutAffinity::Downstream)
        .rect;
    let origin_x = snap.caret_rect.x - local_caret.x;
    let origin_y = snap.caret_rect.y - local_caret.y;

    let boundaries = grapheme_boundaries(&window_text);
    let mut rects = Vec::with_capacity(boundaries.len().saturating_sub(1));
    let mut u16_pos = 0usize;
    for pair in boundaries.windows(2) {
        let (b0, b1) = (pair[0], pair[1]);
        let cluster = &window_text[b0..b1];
        let u16_len = cluster.encode_utf16().count();
        let u16_end = u16_pos + u16_len;

        let rect = if let Some(sel) = para.selection_rects(b0..b1).into_iter().next() {
            sel.rect
        } else {
            para.caret_rect(b0, TextLayoutAffinity::Downstream).rect
        };
        rects.push(ImeGlyphRectDto {
            utf16_start: u16_pos,
            utf16_end: u16_end,
            x: origin_x + rect.x,
            y: origin_y + rect.y,
            width: rect.width.max(1.0),
            height: rect.height.max(1.0),
        });
        u16_pos = u16_end;
    }
    rects
}

fn find_font_size(tree: &WidgetTree, root_id: WidgetId) -> Option<f32> {
    let widget = tree.get(root_id)?;
    if matches!(widget.kind(), WidgetKind::Text(_) | WidgetKind::RichText(_))
        && let Some(fs) = widget.style().and_then(|s| s.font_size)
        && fs.is_finite()
        && fs > 0.0
    {
        return Some(fs);
    }
    for &child_id in widget.children() {
        if let Some(fs) = find_font_size(tree, child_id) {
            return Some(fs);
        }
    }
    widget
        .style()
        .and_then(|s| s.font_size)
        .filter(|fs| fs.is_finite() && *fs > 0.0)
}
