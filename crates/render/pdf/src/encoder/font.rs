//! PDF 1.4 font resource builders and text encoding (WinAnsi Type1 + CJK Type0 UTF-16BE).

use std::fmt::Write as _;

/// Returns `true` when `text` contains any non-ASCII character requiring the Type0 CJK font `/F3`.
pub(super) fn needs_cjk_font(text: &str) -> bool {
    !text.is_ascii()
}

/// Escapes printable ASCII text into a PDF literal string body (`(...)`).
pub(super) fn escape_pdf_literal(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii() && !c.is_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

/// Encodes text as uppercase big-endian UCS-2 / UTF-16BE hex digits (without angle brackets) for
/// PDF 1.4 `/Encoding /UniGB-UCS2-H` Type0 text operators.
pub(super) fn encode_utf16be_hex(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 4);
    for ch in text.chars() {
        let code = u32::from(ch);
        let unit = if code <= 0xFFFF { code as u16 } else { 0xFFFD };
        let _ = write!(out, "{unit:04X}");
    }
    out
}

/// Encodes a PDF `/Info` metadata text string: WinAnsi literal for pure ASCII, or UTF-16BE with
/// BOM (`<FEFF...>`) when non-ASCII characters are present.
pub(super) fn encode_pdf_info_string(text: &str) -> String {
    if !needs_cjk_font(text) {
        return format!("({})", escape_pdf_literal(text));
    }
    let mut out = String::with_capacity(text.len() * 4 + 6);
    out.push_str("<FEFF");
    let mut buf = [0u16; 2];
    for ch in text.chars() {
        for unit in ch.encode_utf16(&mut buf) {
            let _ = write!(out, "{unit:04X}");
        }
    }
    out.push('>');
    out
}

/// Standard PDF 1.4 Type0 composite font dictionary (`/F3`) using `UniGB-UCS2-H`.
pub(super) fn type0_font_dict(cid_font_obj_id: usize) -> Vec<u8> {
    format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [ {cid_font_obj_id} 0 R ] >>"
    )
    .into_bytes()
}

/// Descendant CIDFontType0 dictionary referencing Adobe-GB1-4 and standard half-width ASCII metrics.
pub(super) fn cid_font_dict(descriptor_obj_id: usize) -> Vec<u8> {
    format!(
        "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> /FontDescriptor {descriptor_obj_id} 0 R /DW 1000 /W [ 1 95 500 ] >>"
    )
    .into_bytes()
}

/// Standard FontDescriptor dictionary paired with `/STSong-Light` CIDFontType0.
pub(super) fn cjk_font_descriptor_dict() -> Vec<u8> {
    b"<< /Type /FontDescriptor /FontName /STSong-Light /Flags 4 /FontBBox [-250 -250 1000 1000] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>".to_vec()
}

/// Emits a searchable PDF text operator using `/F1` (Helvetica), `/F2` (Courier), or `/F3`
/// (Type0 CJK with UTF-16BE hex string) automatically based on text content.
pub(super) fn write_text_draw(
    out: &mut String,
    text: &str,
    x: f32,
    baseline_y: f32,
    size: f32,
    is_mono: bool,
    used_cjk: &mut bool,
) {
    if needs_cjk_font(text) {
        *used_cjk = true;
        let hex = encode_utf16be_hex(text);
        let _ = writeln!(
            out,
            "BT /F3 {size:.2} Tf {x:.2} {baseline_y:.2} Td <{hex}> Tj ET"
        );
    } else {
        let font = if is_mono { "/F2" } else { "/F1" };
        let _ = writeln!(
            out,
            "BT {font} {size:.2} Tf {x:.2} {baseline_y:.2} Td ({}) Tj ET",
            escape_pdf_literal(text)
        );
    }
}

/// Estimates logical horizontal advance width for PDF decoration rules & inline rich-text spans.
pub(super) fn approx_text_advance(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { size * 0.55 } else { size })
        .sum()
}

/// Emits vector underline / strikethrough rules accompanying a text draw call.
pub(super) fn write_text_decorations(
    out: &mut String,
    text: &str,
    x: f32,
    baseline_y: f32,
    size: f32,
    underline: bool,
    strikethrough: bool,
) {
    if !underline && !strikethrough {
        return;
    }
    let approx_w = approx_text_advance(text, size);
    let _ = writeln!(out, "{:.2} w", (size * 0.06).max(0.5));
    if underline {
        let uy = baseline_y - size * 0.12;
        let _ = writeln!(out, "{x:.2} {uy:.2} m {:.2} {uy:.2} l S", x + approx_w);
    }
    if strikethrough {
        let sy = baseline_y + size * 0.30;
        let _ = writeln!(out, "{x:.2} {sy:.2} m {:.2} {sy:.2} l S", x + approx_w);
    }
}
