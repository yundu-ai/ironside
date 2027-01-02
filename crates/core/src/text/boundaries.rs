//! Extended grapheme cluster (UAX #29 via `unicode-segmentation`) and CJK-aware word boundary
//! utilities for [`super::TextEditor`].

use unicode_segmentation::GraphemeCursor;

/// Steps backward by one extended grapheme cluster following Unicode UAX #29.
pub fn prev_grapheme_boundary(s: &str, pos: usize) -> usize {
    let mut cur = pos.min(s.len());
    while cur > 0 && !s.is_char_boundary(cur) {
        cur -= 1;
    }
    if cur == 0 {
        return 0;
    }
    let mut cursor = GraphemeCursor::new(cur, s.len(), true);
    match cursor.prev_boundary(s, 0) {
        Ok(Some(prev)) => prev,
        _ => 0,
    }
}

/// Steps forward by one extended grapheme cluster following Unicode UAX #29.
pub fn next_grapheme_boundary(s: &str, pos: usize) -> usize {
    let mut cur = pos.min(s.len());
    while cur > 0 && !s.is_char_boundary(cur) {
        cur -= 1;
    }
    if cur >= s.len() {
        return s.len();
    }
    let mut cursor = GraphemeCursor::new(cur, s.len(), true);
    match cursor.next_boundary(s, 0) {
        Ok(Some(next)) => next,
        _ => s.len(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Whitespace,
    AsciiWord,
    Cjk,
    Punctuation,
}

fn is_cjk(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x3040..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2A6DF
    )
}

fn classify(c: char) -> CharClass {
    if c.is_whitespace() {
        CharClass::Whitespace
    } else if is_cjk(c) {
        CharClass::Cjk
    } else if c.is_alphanumeric() || c == '_' {
        CharClass::AsciiWord
    } else {
        CharClass::Punctuation
    }
}

pub(super) fn prev_word_boundary(s: &str, mut pos: usize) -> usize {
    while pos > 0 {
        let prev = prev_grapheme_boundary(s, pos);
        let cls = s[prev..pos]
            .chars()
            .next()
            .map_or(CharClass::Whitespace, classify);
        if cls != CharClass::Whitespace {
            break;
        }
        pos = prev;
    }
    if pos == 0 {
        return 0;
    }
    let first_prev = prev_grapheme_boundary(s, pos);
    let target_class = s[first_prev..pos]
        .chars()
        .next()
        .map_or(CharClass::Punctuation, classify);
    pos = first_prev;
    // CJK characters step by single ideograph or contiguous punctuation/ASCII run.
    if target_class == CharClass::Cjk {
        return pos;
    }
    while pos > 0 {
        let prev = prev_grapheme_boundary(s, pos);
        let cls = s[prev..pos]
            .chars()
            .next()
            .map_or(CharClass::Whitespace, classify);
        if cls != target_class {
            break;
        }
        pos = prev;
    }
    pos
}

pub(super) fn next_word_boundary(s: &str, mut pos: usize) -> usize {
    if pos >= s.len() {
        return s.len();
    }
    let first_next = next_grapheme_boundary(s, pos);
    let first_class = s[pos..first_next]
        .chars()
        .next()
        .map_or(CharClass::Whitespace, classify);

    if first_class == CharClass::Cjk {
        pos = first_next;
    } else {
        pos = first_next;
        while pos < s.len() {
            let next = next_grapheme_boundary(s, pos);
            let cls = s[pos..next]
                .chars()
                .next()
                .map_or(CharClass::Whitespace, classify);
            if cls != first_class {
                break;
            }
            pos = next;
        }
    }
    while pos < s.len() {
        let next = next_grapheme_boundary(s, pos);
        let cls = s[pos..next]
            .chars()
            .next()
            .map_or(CharClass::Whitespace, classify);
        if cls != CharClass::Whitespace {
            break;
        }
        pos = next;
    }
    pos
}

/// Returns `(start, end)` byte range of the word or token under `byte_pos` (for double-click).
pub(super) fn word_range_at(s: &str, byte_pos: usize) -> (usize, usize) {
    if s.is_empty() {
        return (0, 0);
    }
    let mut pos = byte_pos.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    if pos == s.len() {
        pos = prev_grapheme_boundary(s, pos);
    }
    let next = next_grapheme_boundary(s, pos);
    let target = s[pos..next]
        .chars()
        .next()
        .map_or(CharClass::Whitespace, classify);
    let mut start = pos;
    let mut end = next;
    if target != CharClass::Cjk {
        while start > 0 {
            let prev = prev_grapheme_boundary(s, start);
            let cls = s[prev..start]
                .chars()
                .next()
                .map_or(CharClass::Whitespace, classify);
            if cls != target {
                break;
            }
            start = prev;
        }
        while end < s.len() {
            let n = next_grapheme_boundary(s, end);
            let cls = s[end..n]
                .chars()
                .next()
                .map_or(CharClass::Whitespace, classify);
            if cls != target {
                break;
            }
            end = n;
        }
    }
    (start, end)
}

pub(super) fn byte_offset_for_char_col(
    s: &str,
    line_start: usize,
    line_end: usize,
    col: usize,
) -> usize {
    let mut offset = line_start;
    for (idx, ch) in s[line_start..line_end].chars().enumerate() {
        if idx == col {
            return offset;
        }
        offset += ch.len_utf8();
    }
    line_end
}
