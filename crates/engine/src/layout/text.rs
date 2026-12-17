use ironside_core::geometry::Size;
use ironside_core::style::Style;

/// Measures text in logical coordinates, decoupling layout from concrete font or terminal backends.
pub trait TextMeasurer {
    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32>;

    /// Optional metrics fingerprint used by `LayoutTree` to retain or invalidate cached text
    /// measurements across computes. Defaults to `None` (remeasure every pass).
    fn metrics_fingerprint(&self) -> Option<u64> {
        None
    }
}

const DEFAULT_CHAR_WIDTH_RATIO: f32 = 0.6;
const DEFAULT_LINE_HEIGHT_RATIO: f32 = 1.5;
pub(crate) const DEFAULT_FONT_SIZE: f32 = 14.0;

/// Truncates a single line of `text` to fit within `max_width` using `measurer`, appending `'…'`
/// when truncation occurs.
pub fn truncate_with_ellipsis(
    text: &str,
    max_width: f32,
    font_size: f32,
    letter_spacing: f32,
    measurer: &dyn TextMeasurer,
) -> String {
    let single_line = text.lines().next().unwrap_or("");
    if !max_width.is_finite() || max_width <= 0.0 || single_line.is_empty() {
        return String::new();
    }
    let spacing = if letter_spacing.is_finite() {
        letter_spacing.max(0.0)
    } else {
        0.0
    };
    let measure_style = Style {
        font_size: Some(font_size),
        ..Style::default()
    };
    let width_of = |s: &str| -> f32 {
        let base = measurer.measure(s, Some(&measure_style), None).width;
        let count = s.chars().count();
        base + spacing * count.saturating_sub(1) as f32
    };
    if width_of(single_line) <= max_width {
        return single_line.to_string();
    }
    let ellipsis = "…";
    if width_of(ellipsis) > max_width {
        return String::new();
    }
    let mut best = String::new();
    let mut candidate = String::new();
    for ch in single_line.chars() {
        candidate.push(ch);
        let mut with_ellipsis = candidate.clone();
        with_ellipsis.push('…');
        if width_of(&with_ellipsis) <= max_width {
            best = with_ellipsis;
        } else {
            break;
        }
    }
    if best.is_empty() {
        ellipsis.to_string()
    } else {
        best
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum MetricsMode {
    Proportional,
    Fixed { char_width: f32, line_height: f32 },
}

/// Deterministic monospace `TextMeasurer` for offline tests and benchmarks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonospaceTextMeasurer {
    mode: MetricsMode,
}

impl MonospaceTextMeasurer {
    /// Creates a proportional measurer defaulting to font size `14.0` (`0.6` char width ratio, `1.5` line height ratio).
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a fixed-cell measurer that ignores `Style::font_size`.
    pub fn fixed(char_width: f32, line_height: f32) -> Self {
        Self {
            mode: MetricsMode::Fixed {
                char_width: char_width.max(0.0),
                line_height: line_height.max(0.0),
            },
        }
    }

    fn cell_metrics(&self, style: Option<&Style>) -> (f32, f32) {
        match self.mode {
            MetricsMode::Proportional => {
                let font_size = style
                    .and_then(|s| s.font_size)
                    .filter(|fs| fs.is_finite() && *fs > 0.0)
                    .unwrap_or(DEFAULT_FONT_SIZE);
                (
                    font_size * DEFAULT_CHAR_WIDTH_RATIO,
                    font_size * DEFAULT_LINE_HEIGHT_RATIO,
                )
            }
            MetricsMode::Fixed {
                char_width,
                line_height,
            } => (char_width, line_height),
        }
    }
}

impl Default for MonospaceTextMeasurer {
    fn default() -> Self {
        Self {
            mode: MetricsMode::Proportional,
        }
    }
}

impl TextMeasurer for MonospaceTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(match self.mode {
            MetricsMode::Proportional => 1,
            MetricsMode::Fixed {
                char_width,
                line_height,
            } => {
                let lo = u64::from(char_width.to_bits());
                let hi = u64::from(line_height.to_bits()) << 32;
                (hi | lo) ^ 0xA5A5_5A5A_u64
            }
        })
    }

    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }

        let (char_width, line_height) = self.cell_metrics(style);
        let max_chars = max_width
            .filter(|w| w.is_finite())
            .filter(|_| char_width > 0.0)
            .map(|w| ((w.max(0.0) / char_width).floor() as usize).max(1));

        let mut total_lines: usize = 0;
        let mut max_line_chars: usize = 0;

        for raw_line in text.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let (lines, widest) = match max_chars {
                Some(limit) => wrap_paragraph(line, limit),
                None => (1, line.chars().count()),
            };
            total_lines += lines;
            max_line_chars = max_line_chars.max(widest);
        }

        Size::new(
            max_line_chars as f32 * char_width,
            total_lines as f32 * line_height,
        )
    }
}

fn wrap_paragraph(paragraph: &str, max_chars: usize) -> (usize, usize) {
    debug_assert!(max_chars >= 1);

    let total_chars = paragraph.chars().count();
    if total_chars == 0 {
        return (1, 0);
    }
    if total_chars <= max_chars {
        return (1, total_chars);
    }

    let mut lines: usize = 0;
    let mut max_line_chars: usize = 0;
    let mut current_len: usize = 0;
    let mut saw_word = false;

    for word in paragraph.split_whitespace() {
        saw_word = true;
        let word_len = word.chars().count();

        if current_len == 0 {
            place_word(
                word_len,
                max_chars,
                &mut lines,
                &mut max_line_chars,
                &mut current_len,
            );
        } else if current_len + 1 + word_len <= max_chars {
            current_len += 1 + word_len;
        } else {
            lines += 1;
            max_line_chars = max_line_chars.max(current_len);
            current_len = 0;
            place_word(
                word_len,
                max_chars,
                &mut lines,
                &mut max_line_chars,
                &mut current_len,
            );
        }
    }

    if !saw_word {
        let ws_lines = total_chars.div_ceil(max_chars);
        return (ws_lines, total_chars.min(max_chars));
    }

    if current_len > 0 {
        lines += 1;
        max_line_chars = max_line_chars.max(current_len);
    }

    (lines, max_line_chars)
}

fn place_word(
    word_len: usize,
    max_chars: usize,
    lines: &mut usize,
    max_line_chars: &mut usize,
    current_len: &mut usize,
) {
    if word_len <= max_chars {
        *current_len = word_len;
    } else {
        let full_lines = (word_len - 1) / max_chars;
        *lines += full_lines;
        *max_line_chars = (*max_line_chars).max(max_chars);
        *current_len = word_len - full_lines * max_chars;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fixed_measurer_single_line_and_newlines() {
        let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
        assert_eq!(measurer.measure("", None, None), Size::zero());
        assert_eq!(measurer.measure("hello", None, None), Size::new(50.0, 20.0));
        assert_eq!(
            measurer.measure("hi\nworld", None, None),
            Size::new(50.0, 40.0)
        );
        assert_eq!(
            measurer.measure("a\n\nb", None, None),
            Size::new(10.0, 60.0)
        );
    }

    #[test]
    fn test_fixed_measurer_wrapping_and_edge_widths() {
        let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

        assert_eq!(
            measurer.measure("hello world", None, Some(60.0)),
            Size::new(50.0, 40.0)
        );

        assert_eq!(
            measurer.measure("abcdefghij", None, Some(40.0)),
            Size::new(40.0, 60.0)
        );

        assert_eq!(
            measurer.measure("abcdefgh", None, Some(40.0)),
            Size::new(40.0, 40.0)
        );

        assert_eq!(
            measurer.measure("abc", None, Some(0.0)),
            Size::new(10.0, 60.0)
        );
        assert_eq!(
            measurer.measure("abc", None, Some(-5.0)),
            Size::new(10.0, 60.0)
        );
        assert_eq!(
            measurer.measure("abc", None, Some(5.0)),
            Size::new(10.0, 60.0)
        );
    }

    #[test]
    fn test_default_proportional_measurer_uses_font_size() {
        let measurer = MonospaceTextMeasurer::default();
        let default_size = measurer.measure("abcd", None, None);
        assert!((default_size.width - 4.0 * 14.0 * 0.6).abs() < 1e-4);
        assert!((default_size.height - 14.0 * 1.5).abs() < 1e-4);

        let custom_style = Style {
            font_size: Some(20.0),
            ..Style::default()
        };
        let custom_size = measurer.measure("abcd", Some(&custom_style), None);
        assert!((custom_size.width - 4.0 * 20.0 * 0.6).abs() < 1e-4);
        assert!((custom_size.height - 20.0 * 1.5).abs() < 1e-4);
    }
}
