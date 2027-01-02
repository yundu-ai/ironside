use ironside_core::geometry::Size;
use ironside_core::style::Style;

use super::text::{MonospaceTextMeasurer, TextMeasurer};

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
