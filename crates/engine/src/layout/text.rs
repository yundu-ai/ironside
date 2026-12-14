use ironside_core::geometry::Size;
use ironside_core::style::Style;

/// 文本尺寸测量协议。
///
/// 由具体 `Renderer` 或测试替身实现，用于在不耦合字体引擎或终端字符宽度的前提下
/// 为布局引擎提供文本节点的逻辑宽高。
pub trait TextMeasurer {
    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32>;

    /// 返回可选的度量指纹，供 `LayoutTree` 在同一测量器复用时保留增量缓存、
    /// 切换不同测量器时自动失效旧文本缓存。默认返回 `None`（每次重算重新测量文本）。
    fn metrics_fingerprint(&self) -> Option<u64> {
        None
    }
}

const DEFAULT_CHAR_WIDTH_RATIO: f32 = 0.6;
const DEFAULT_LINE_HEIGHT_RATIO: f32 = 1.5;
pub(crate) const DEFAULT_FONT_SIZE: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum MetricsMode {
    Proportional,
    Fixed { char_width: f32, line_height: f32 },
}

/// 确定性的等宽文本测量默认实现，供离线测试与基准复用。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonospaceTextMeasurer {
    mode: MetricsMode,
}

impl MonospaceTextMeasurer {
    /// 创建按字号比例估算的等宽测量器（默认字号 `14.0`，字符宽比 `0.6`，行高比 `1.5`）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 创建固定单元格宽高的等宽测量器（忽略 `Style::font_size`），适合确定性测试。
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

/// 将单段不含 `\n` 的文本按最多 `max_chars`（>= 1）字符进行折行，返回 `(行数, 最宽行字符数)`。
/// 优先按空白分词折行；单个超长词按字符硬切，确保永不死循环或 panic。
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

        // Word wrap: "hello" (5) + "world" (5) at max 60 -> 2 lines of width 50
        assert_eq!(
            measurer.measure("hello world", None, Some(60.0)),
            Size::new(50.0, 40.0)
        );

        // Long word character wrap: 10 chars at max 40 (4 chars/line) -> 3 lines
        assert_eq!(
            measurer.measure("abcdefghij", None, Some(40.0)),
            Size::new(40.0, 60.0)
        );

        // Exact multiple long word: 8 chars at max 40 -> 2 lines
        assert_eq!(
            measurer.measure("abcdefgh", None, Some(40.0)),
            Size::new(40.0, 40.0)
        );

        // Zero or narrower-than-char max_width: never panics, 1 char per line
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
