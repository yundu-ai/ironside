//! Android system CJK font discovery and `fonts.xml` fallback parsing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{has_font_extension, push_candidate, scan_extra_font_files};

const ANDROID_PRIMARY_LATIN: &str = "Roboto-Regular.ttf";
const ANDROID_FALLBACK_PROBES: &[&str] = &[
    "Roboto-Regular.ttf",
    "NotoSansCJK-Regular.ttc",
    "NotoSansSymbols-Regular-Subsetted.ttf",
    "NotoSansSymbols-Regular-Subsetted2.ttf",
    "DroidSansFallback.ttf",
];

/// Discovers Android system font paths in deterministic priority order with deduplication.
///
/// Priority order:
/// 1. Primary Latin UI font (`Roboto-Regular.ttf`) if present.
/// 2. `zh-Hans` / `und-Hans` (then `zh-CN`) fallback fonts declared in `fonts_xml_path` (if given
///    and readable), preferring sans-serif entries ahead of `fallbackFor="serif"`.
/// 3. Standard Android fallback probes (`NotoSansCJK-Regular.ttc`, `NotoSansSymbols-*`,
///    `DroidSansFallback.ttf`).
/// 4. Lexicographically sorted extra CJK / Symbols / Roboto / DroidSans font files in `fonts_dir`.
///
/// Android emoji fonts (such as `NotoColorEmoji.ttf`) are intentionally skipped: they are
/// color-bitmap fonts that Swash rasterizes to an empty 1×0 mask, and cosmic-text picks them
/// ahead of the outline symbol/CJK fonts for emoji-capable characters such as `↗` (U+2197),
/// leaving a blank glyph with reserved advance width. Skipping them lets those symbols fall back
/// to `Noto Sans Symbols` / `Noto Sans CJK`.
pub fn discover_android_system_font_paths(
    fonts_dir: &Path,
    fonts_xml_path: Option<&Path>,
    limit: usize,
) -> Vec<PathBuf> {
    if limit == 0 || !fonts_dir.is_dir() {
        return Vec::new();
    }

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();

    push_candidate(fonts_dir, ANDROID_PRIMARY_LATIN, &mut seen, &mut out);

    if let Some(xml_path) = fonts_xml_path
        && let Ok(xml) = std::fs::read_to_string(xml_path)
    {
        for name in parse_android_zh_hans_fonts(&xml) {
            push_candidate(fonts_dir, &name, &mut seen, &mut out);
        }
    }

    for probe in ANDROID_FALLBACK_PROBES {
        push_candidate(fonts_dir, probe, &mut seen, &mut out);
    }

    for extra in scan_extra_font_files(fonts_dir, &seen, is_android_extra_font_name) {
        if seen.insert(extra.clone()) {
            out.push(extra);
        }
    }

    out.truncate(limit);
    out
}

fn is_android_extra_font_name(name: &str) -> bool {
    has_font_extension(name)
        && (name.contains("CJK")
            || name.contains("Hans")
            || name.contains("Symbols")
            || name.contains("DroidSans")
            || name.contains("Roboto"))
}

/// Extracts Simplified Chinese (`zh-Hans`, `und-Hans`, `zh-CN`) font filenames from Android
/// `fonts.xml` content in priority order, ignoring XML comments and non-Simplified-Chinese
/// language blocks (such as `ja`, `ko`, or `zh-Hant`).
fn parse_android_zh_hans_fonts(xml: &str) -> Vec<String> {
    let stripped = strip_xml_comments(xml);
    let mut buckets: [Vec<String>; 6] = Default::default();
    let mut cursor = stripped.as_str();

    while let Some(fam_start) = find_tag_start(cursor, "family") {
        let after_start = &cursor[fam_start..];
        let Some(open_end) = after_start.find('>') else {
            break;
        };
        let open_tag = &after_start[..open_end];
        let body_start = &after_start[open_end + 1..];
        if open_tag.ends_with('/') {
            cursor = body_start;
            continue;
        }
        let Some(close_idx) = body_start.find("</family>") else {
            break;
        };
        let body = &body_start[..close_idx];
        cursor = &body_start[close_idx + "</family>".len()..];

        let Some(lang_attr) = extract_xml_attr(open_tag, "lang") else {
            continue;
        };
        let Some(lang_tier) = zh_hans_lang_tier(lang_attr) else {
            continue;
        };

        for (font_name, is_serif_fallback) in parse_family_font_entries(body) {
            let bucket_idx = lang_tier * 2 + usize::from(is_serif_fallback);
            if !buckets[bucket_idx].contains(&font_name) {
                buckets[bucket_idx].push(font_name);
            }
        }
    }

    let mut out = Vec::new();
    for bucket in buckets {
        for name in bucket {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

fn strip_xml_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn find_tag_start(haystack: &str, tag: &str) -> Option<usize> {
    let needle = format!("<{tag}");
    let mut offset = 0;
    while let Some(pos) = haystack[offset..].find(&needle) {
        let abs = offset + pos;
        let next_idx = abs + needle.len();
        let next_byte = haystack.as_bytes().get(next_idx).copied();
        if matches!(next_byte, Some(b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')) {
            return Some(abs);
        }
        offset = next_idx;
    }
    None
}

fn extract_xml_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(pos) = rest.find(attr) {
        let before_ok = pos == 0
            || rest.as_bytes()[pos - 1].is_ascii_whitespace()
            || rest.as_bytes()[pos - 1] == b'<';
        let after = &rest[pos + attr.len()..];
        if before_ok {
            let trimmed = after.trim_start();
            if let Some(after_eq) = trimmed.strip_prefix('=') {
                let val_start = after_eq.trim_start();
                if let Some(quote) = val_start
                    .bytes()
                    .next()
                    .filter(|&b| b == b'"' || b == b'\'')
                {
                    let inner = &val_start[1..];
                    if let Some(end_q) = inner.find(quote as char) {
                        return Some(&inner[..end_q]);
                    }
                }
            }
        }
        rest = after;
    }
    None
}

fn zh_hans_lang_tier(lang_attr: &str) -> Option<usize> {
    let mut best: Option<usize> = None;
    for raw_tag in lang_attr.split([',', ' ']) {
        let tag = raw_tag.trim().to_ascii_lowercase();
        let tier = match tag.as_str() {
            "zh-hans" | "zh-hans-cn" => Some(0),
            "und-hans" => Some(1),
            "zh-cn" => Some(2),
            _ => None,
        };
        if let Some(t) = tier {
            best = Some(best.map_or(t, |cur| cur.min(t)));
        }
    }
    best
}

fn parse_family_font_entries(body: &str) -> Vec<(String, bool)> {
    let mut entries = Vec::new();
    let mut cursor = body;
    while let Some(font_start) = find_tag_start(cursor, "font") {
        let after_start = &cursor[font_start..];
        let Some(open_end) = after_start.find('>') else {
            break;
        };
        let open_tag = &after_start[..open_end];
        let content_start = &after_start[open_end + 1..];
        if open_tag.ends_with('/') {
            cursor = content_start;
            continue;
        }
        let Some(close_idx) = content_start.find("</font>") else {
            break;
        };
        let inner = &content_start[..close_idx];
        cursor = &content_start[close_idx + "</font>".len()..];

        // Variable font entries may contain child `<axis .../>` tags after the filename.
        let filename = inner.split('<').next().unwrap_or("").trim();
        if filename.is_empty() {
            continue;
        }
        let is_serif = extract_xml_attr(open_tag, "fallbackFor")
            .is_some_and(|v| v.eq_ignore_ascii_case("serif"));
        entries.push((filename.to_string(), is_serif));
    }
    entries
}
