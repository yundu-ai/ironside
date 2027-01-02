//! Pure-Rust extended grapheme cluster segmentation and terminal display width calculation.
//!
//! Shared across [`super::CellBuffer`], [`crate::TerminalTextMeasurer`], negative left-clipping in
//! text painting, and ANSI diff cursor advancement so layout width and terminal cursor movement
//! never diverge.

use unicode_width::UnicodeWidthChar;

/// A single segmented grapheme cluster together with its byte offset and terminal column width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grapheme<'a> {
    pub(crate) text: &'a str,
    pub(crate) byte_start: usize,
    pub(crate) width: usize,
}

/// Iterator yielding extended grapheme clusters from a UTF-8 string slice.
#[derive(Debug, Clone)]
pub(crate) struct GraphemeIter<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Iterator for GraphemeIter<'a> {
    type Item = Grapheme<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let rest = self.text.get(self.pos..)?;
        let mut chars = rest.char_indices();
        let (_, first) = chars.next()?;

        let start = self.pos;
        let mut end = start + first.len_utf8();

        if first.is_control() {
            // Keep CRLF paired as a single zero-width control cluster (UAX #29 GB3).
            if first == '\r' && self.text[end..].starts_with('\n') {
                end += 1;
            }
            self.pos = end;
            return Some(Grapheme {
                text: &self.text[start..end],
                byte_start: start,
                width: 0,
            });
        }

        if is_regional_indicator(first) {
            // Pair Regional Indicators two-by-two for country flags (UAX #29 GB12/GB13).
            if let Some(next_ch) = self.text[end..].chars().next()
                && is_regional_indicator(next_ch)
            {
                end += next_ch.len_utf8();
            }
            end = consume_trailing_extends(self.text, end);
            self.pos = end;
            let cluster = &self.text[start..end];
            return Some(Grapheme {
                text: cluster,
                byte_start: start,
                width: grapheme_width(cluster),
            });
        }

        let can_zwj_join = is_emoji_candidate(first);
        while let Some(next_ch) = self.text[end..].chars().next() {
            if next_ch.is_control() {
                break;
            }
            if is_combining_or_extend(next_ch) {
                end += next_ch.len_utf8();
                continue;
            }
            if next_ch == '\u{200D}' {
                end += next_ch.len_utf8();
                // UAX #29 GB11: join emoji pictographs across ZWJ.
                if can_zwj_join
                    && let Some(after_zwj) = self.text[end..].chars().next()
                    && is_emoji_candidate(after_zwj)
                {
                    end += after_zwj.len_utf8();
                    continue;
                }
                break;
            }
            break;
        }

        self.pos = end;
        let cluster = &self.text[start..end];
        Some(Grapheme {
            text: cluster,
            byte_start: start,
            width: grapheme_width(cluster),
        })
    }
}

/// Returns an iterator over the extended grapheme clusters in `text`.
pub(crate) fn graphemes(text: &str) -> GraphemeIter<'_> {
    GraphemeIter { text, pos: 0 }
}

/// Computes the terminal column display width (`0`, `1`, or `2`) of a single grapheme cluster.
pub(crate) fn grapheme_width(cluster: &str) -> usize {
    compute_cluster_width(cluster.chars())
}

/// Computes the terminal column display width of a [`super::Cell`]'s inline grapheme storage.
pub(crate) fn cell_grapheme_width(ch: char, extra: &[char]) -> usize {
    compute_cluster_width(std::iter::once(ch).chain(extra.iter().copied()))
}

/// Computes the total terminal display column width of a single-line string.
pub(crate) fn display_width(text: &str) -> usize {
    graphemes(text).map(|g| g.width).sum()
}

fn consume_trailing_extends(text: &str, mut end: usize) -> usize {
    while let Some(next_ch) = text[end..].chars().next() {
        if !next_ch.is_control() && is_combining_or_extend(next_ch) {
            end += next_ch.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn compute_cluster_width(mut chars: impl Iterator<Item = char>) -> usize {
    let Some(first) = chars.next() else {
        return 0;
    };
    if first.is_control() {
        return 0;
    }

    let first_is_ri = is_regional_indicator(first);
    let first_is_emoji = is_emoji_candidate(first);
    let first_is_keycap = is_keycap_base(first);

    let mut ri_count = usize::from(first_is_ri);
    let mut last_vs: Option<char> = None;
    let mut has_skin_tone = false;
    let mut has_keycap_enclosing = false;
    let mut saw_zwj = false;
    let mut has_zwj_join = false;

    for ch in chars {
        if is_regional_indicator(ch) {
            ri_count += 1;
        }
        if ch == '\u{FE0F}' || ch == '\u{FE0E}' {
            last_vs = Some(ch);
        } else if is_skin_tone_modifier(ch) {
            has_skin_tone = true;
        } else if ch == '\u{20E3}' {
            has_keycap_enclosing = true;
        } else if ch == '\u{200D}' {
            saw_zwj = true;
        } else if saw_zwj && is_emoji_candidate(ch) {
            has_zwj_join = true;
        }
    }

    if first_is_ri && ri_count >= 2 {
        return 2;
    }

    if first_is_keycap && has_keycap_enclosing {
        return if last_vs == Some('\u{FE0E}') { 1 } else { 2 };
    }

    if first_is_emoji && (has_zwj_join || has_skin_tone) {
        return 2;
    }

    if first_is_emoji && let Some(vs) = last_vs {
        return if vs == '\u{FE0F}' { 2 } else { 1 };
    }

    UnicodeWidthChar::width(first).unwrap_or(0)
}

#[inline]
fn is_regional_indicator(ch: char) -> bool {
    matches!(ch as u32, 0x1F1E6..=0x1F1FF)
}

#[inline]
fn is_skin_tone_modifier(ch: char) -> bool {
    matches!(ch as u32, 0x1F3FB..=0x1F3FF)
}

#[inline]
fn is_variation_selector(ch: char) -> bool {
    matches!(ch as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

#[inline]
fn is_emoji_tag(ch: char) -> bool {
    matches!(ch as u32, 0xE0020..=0xE007F)
}

#[inline]
fn is_keycap_base(ch: char) -> bool {
    matches!(ch, '0'..='9' | '#' | '*')
}

#[inline]
fn is_combining_or_extend(ch: char) -> bool {
    is_skin_tone_modifier(ch)
        || is_variation_selector(ch)
        || ch == '\u{20E3}'
        || is_emoji_tag(ch)
        || (!ch.is_control() && ch != '\u{200D}' && UnicodeWidthChar::width(ch) == Some(0))
}

#[inline]
fn is_emoji_candidate(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00A9
            | 0x00AE
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x21AA
            | 0x231A..=0x23FF
            | 0x24C2
            | 0x25AA..=0x25FE
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1FAFF
            | 0x1FC00..=0x1FFFD
    )
}
