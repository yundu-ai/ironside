//! WHATWG MIME Sniffing Standard (§6) magic-byte detection with extension fallback.

use std::io::Read;
use std::path::Path;

/// Number of leading bytes read when sniffing file content (WHATWG §7 recommends up to 1445;
/// 512 bytes covers all binary magic headers and XML/SVG prologs).
const SNIFF_BUFFER_LEN: usize = 512;

/// Detects a standard MIME type from leading file bytes according to WHATWG MIME Sniffing §6.
pub fn sniff_mime_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.is_empty() {
        return None;
    }

    // Images (WHATWG §6.1)
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 14
        && &bytes[0..4] == b"RIFF"
        && &bytes[8..12] == b"WEBP"
        && &bytes[12..14] == b"VP"
    {
        return Some("image/webp");
    }
    if bytes.starts_with(b"BM") {
        return Some("image/bmp");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) || bytes.starts_with(&[0x00, 0x00, 0x02, 0x00])
    {
        return Some("image/x-icon");
    }

    // Archives / Docs / WASM (WHATWG §6.3 & standard binary signatures)
    if bytes.starts_with(b"%PDF-") {
        return Some("application/pdf");
    }
    if bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]) {
        return Some("application/zip");
    }
    if bytes.starts_with(&[0x1F, 0x8B, 0x08]) {
        return Some("application/gzip");
    }
    if bytes.starts_with(b"\x00asm") {
        return Some("application/wasm");
    }

    // Audio / Video (WHATWG §6.2)
    if bytes.starts_with(b"OggS") {
        return Some("application/ogg");
    }
    if bytes.starts_with(b"ID3") || is_mp3_frame_sync(bytes) {
        return Some("audio/mpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        return Some("audio/wav");
    }
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        return Some("video/mp4");
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(sniff_ebml_container(bytes));
    }

    // Text-based XML/SVG signatures (after optional UTF-8 BOM and ASCII whitespace)
    if is_svg_document(bytes) {
        return Some("image/svg+xml");
    }

    None
}

/// Reads up to 512 leading bytes from `path` and sniffs its MIME type.
pub(crate) fn sniff_file_mime_type(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; SNIFF_BUFFER_LEN];
    let mut total = 0;
    while total < buf.len() {
        match file.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if total == 0 {
        return None;
    }
    sniff_mime_type(&buf[..total]).map(str::to_string)
}

/// Infers a standard MIME type from a file extension for [`PickedItem`] metadata.
pub fn infer_mime_type(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "heic" => "image/heic",
        "svg" => "image/svg+xml",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "html" | "htm" => "text/html",
        "csv" => "text/csv",
        "zip" => "application/zip",
        _ => return None,
    };
    Some(mime.to_string())
}

fn is_mp3_frame_sync(bytes: &[u8]) -> bool {
    if bytes.len() < 2 || bytes[0] != 0xFF || (bytes[1] & 0xE0) != 0xE0 {
        return false;
    }
    // Reject reserved MPEG version (01) and reserved layer (00).
    let version = (bytes[1] >> 3) & 0x03;
    let layer = (bytes[1] >> 1) & 0x03;
    if version == 0x01 || layer == 0x00 {
        return false;
    }
    if bytes.len() >= 3 {
        let bitrate_index = (bytes[2] >> 4) & 0x0F;
        let sample_rate_index = (bytes[2] >> 2) & 0x03;
        if bitrate_index == 0x0F || sample_rate_index == 0x03 {
            return false;
        }
    }
    true
}

fn sniff_ebml_container(bytes: &[u8]) -> &'static str {
    if contains_ascii_case_insensitive(bytes, b"matroska") {
        "video/x-matroska"
    } else {
        "video/webm"
    }
}

fn is_svg_document(bytes: &[u8]) -> bool {
    let trimmed = strip_utf8_bom_and_ascii_whitespace(bytes);
    if starts_with_svg_tag(trimmed) {
        return true;
    }
    starts_with_ascii_case_insensitive(trimmed, b"<?xml") && contains_svg_tag(trimmed)
}

fn strip_utf8_bom_and_ascii_whitespace(mut bytes: &[u8]) -> &[u8] {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        bytes = rest;
    }
    while let Some((&first, rest)) = bytes.split_first() {
        if matches!(first, b' ' | b'\t' | b'\n' | b'\r' | 0x0C) {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn starts_with_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack[..needle.len()].eq_ignore_ascii_case(needle)
}

fn is_tag_boundary(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0C | b'>' | b'/')
}

fn starts_with_svg_tag(bytes: &[u8]) -> bool {
    if !starts_with_ascii_case_insensitive(bytes, b"<svg") {
        return false;
    }
    bytes.get(4).is_none_or(|&b| is_tag_boundary(b))
}

fn contains_svg_tag(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    (0..=bytes.len() - 4).any(|i| starts_with_svg_tag(&bytes[i..]))
}

fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}
