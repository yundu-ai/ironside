//! 终端文本测量器：以 `1.0 逻辑单位 = 1 单元格` 实现 [`TextMeasurer`]。

use ironside_core::geometry::Size;
use ironside_core::style::Style;
use ironside_engine::layout::TextMeasurer;
use unicode_width::UnicodeWidthChar;

/// 基于 `unicode-width` 的终端单元格文本测量器。
///
/// 英文等窄字符占 1 列、中文等宽字符占 2 列、每行占 1 逻辑单位高度；
/// 当存在 `max_width` 约束时按单元格列宽自动折行。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminalTextMeasurer;

impl TextMeasurer for TerminalTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        // ASCII "TERMINAL"
        Some(0x5445_524D_494E_414C)
    }

    fn measure(&self, text: &str, _style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }

        let max_cols = max_width.and_then(|w| {
            if w.is_nan() || w == f32::INFINITY {
                None
            } else if w <= 0.0 {
                Some(0)
            } else {
                Some(w.floor() as usize)
            }
        });

        let mut total_lines: usize = 0;
        let mut max_used_cols: usize = 0;

        for raw_line in text.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let (lines, widest) = match max_cols {
                Some(limit) => wrap_line_by_width(line, limit),
                None => (1, line_display_width(line)),
            };
            total_lines += lines;
            max_used_cols = max_used_cols.max(widest);
        }

        Size::new(max_used_cols as f32, total_lines as f32)
    }
}

fn line_display_width(line: &str) -> usize {
    line.chars()
        .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
        .sum()
}

/// 将单行文本按显示列宽折行，返回 `(总行数, 最宽行使用列数)`。
///
/// 即使 `max_cols == 0` 或单个双宽字符超出 `max_cols == 1`，也会在空行上至少放置一个字符，
/// 保证总能前进且永不死循环。
fn wrap_line_by_width(line: &str, max_cols: usize) -> (usize, usize) {
    let mut lines: usize = 0;
    let mut max_line_cols: usize = 0;
    let mut current_cols: usize = 0;
    let mut has_visible_char = false;

    for ch in line.chars() {
        let char_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if char_width == 0 {
            continue;
        }
        has_visible_char = true;

        if current_cols == 0 {
            current_cols = char_width;
        } else if current_cols.saturating_add(char_width) <= max_cols {
            current_cols += char_width;
        } else {
            lines += 1;
            max_line_cols = max_line_cols.max(current_cols);
            current_cols = char_width;
        }
    }

    if !has_visible_char {
        return (1, 0);
    }

    if current_cols > 0 {
        lines += 1;
        max_line_cols = max_line_cols.max(current_cols);
    }

    (lines, max_line_cols)
}

#[cfg(test)]
mod tests {
    use ironside_core::geometry::Rect;
    use ironside_core::types::WidgetId;
    use ironside_engine::layout::{
        Constraints, FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree,
    };

    use super::*;

    #[test]
    fn empty_single_and_multiline_measurement() {
        let measurer = TerminalTextMeasurer;
        assert_eq!(measurer.metrics_fingerprint(), Some(0x5445_524D_494E_414C));
        assert_eq!(measurer.measure("", None, None), Size::zero());
        assert_eq!(measurer.measure("Todo", None, None), Size::new(4.0, 1.0));
        assert_eq!(measurer.measure("买牛奶", None, None), Size::new(6.0, 1.0));
        assert_eq!(measurer.measure("A买B牛!", None, None), Size::new(7.0, 1.0));
        assert_eq!(
            measurer.measure("hi\n买牛奶\r\n\nok", None, None),
            Size::new(6.0, 4.0)
        );
    }

    #[test]
    fn constrained_wrapping_handles_mixed_cjk_odd_and_narrow_widths() {
        let measurer = TerminalTextMeasurer;

        // Odd width 5.0 fits two CJK chars (4 cols) on line 1, third char on line 2.
        assert_eq!(
            measurer.measure("买牛奶", None, Some(5.0)),
            Size::new(4.0, 2.0)
        );

        // Mixed ASCII + CJK: "a买b" = 1 + 2 + 1 = 4 cols on line 1, "牛" = 2 cols on line 2.
        assert_eq!(
            measurer.measure("a买b牛", None, Some(4.0)),
            Size::new(4.0, 2.0)
        );

        // Width 2.0: "a" (1), "买" (2, won't fit after 'a'), "b" (1) -> 3 lines, widest 2 cols.
        assert_eq!(
            measurer.measure("a买b", None, Some(2.0)),
            Size::new(2.0, 3.0)
        );

        // Narrower than a single wide char (1.0 / 0.0 / negative): places 1 wide char per line, never hangs.
        assert_eq!(
            measurer.measure("买牛奶", None, Some(1.0)),
            Size::new(2.0, 3.0)
        );
        assert_eq!(
            measurer.measure("买牛奶", None, Some(0.0)),
            Size::new(2.0, 3.0)
        );
        assert_eq!(
            measurer.measure("买牛奶", None, Some(-4.0)),
            Size::new(2.0, 3.0)
        );

        // Non-finite max_width behaves as unconstrained; combining mark adds 0 width.
        assert_eq!(
            measurer.measure("a\u{0301}买", None, Some(f32::INFINITY)),
            Size::new(3.0, 1.0)
        );
    }

    #[test]
    fn integrates_with_layout_tree_compute_for_cjk_wrapping() {
        let mut tree = LayoutTree::new();
        let measurer = TerminalTextMeasurer;

        let root = WidgetId::new(1);
        let cjk_text = WidgetId::new(2);
        let ascii_text = WidgetId::new(3);

        tree.upsert_leaf(cjk_text, None, Some("买牛奶".to_string()));
        tree.upsert_leaf(ascii_text, None, Some("Todo".to_string()));
        tree.upsert_container(
            root,
            Some(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Start,
                    gap: 0.0,
                })),
                width: Some(5.0),
                ..Style::default()
            }),
            &[cjk_text, ascii_text],
        );
        tree.set_root(Some(root));

        tree.compute(Constraints::bounded(5.0, 20.0), &measurer);

        // Root column has explicit width 5.0; "买牛奶" wraps to 4x2, followed by "Todo" (4x1) at y=2.
        assert_eq!(
            tree.geometry(root).unwrap().rect,
            Rect::new(0.0, 0.0, 5.0, 3.0)
        );
        assert_eq!(
            tree.geometry(cjk_text).unwrap().rect,
            Rect::new(0.0, 0.0, 4.0, 2.0)
        );
        assert_eq!(
            tree.geometry(ascii_text).unwrap().rect,
            Rect::new(0.0, 2.0, 4.0, 1.0)
        );
    }
}
