use super::{
    BuiltinLocaleFormatter, DateParts, DateTimeParts, ListStyle, LocaleFormatter, LocaleId,
    RelativeTimeUnit,
};

#[test]
fn builtin_formatter_formats_decimals_currency_percent_dates_relative_and_lists() {
    let f = BuiltinLocaleFormatter::new();
    let en = LocaleId::new("en-US");
    let zh = LocaleId::new("zh-CN");
    let de = LocaleId::new("de-DE");
    let ar = LocaleId::new("ar-SA");

    assert_eq!(f.format_decimal(&en, 1234567.89, 2), "1,234,567.89");
    assert_eq!(f.format_decimal(&de, 1234567.89, 2), "1.234.567,89");
    assert_eq!(f.format_decimal(&zh, 9876.5, 1), "9,876.5");
    assert!(f.format_decimal(&ar, 1234.5, 1).contains('\u{0661}'));

    assert_eq!(f.format_currency(&en, 49.9, "USD"), "$49.90");
    assert_eq!(f.format_currency(&zh, 199.0, "CNY"), "¥199.00");
    assert_eq!(f.format_currency(&de, 12.5, "EUR"), "12,50\u{00A0}€");

    assert_eq!(f.format_percent(&en, 0.256, 1), "25.6%");
    assert_eq!(f.format_percent(&de, 0.256, 1), "25,6\u{00A0}%");

    let date = DateParts::new(2026, 12, 25);
    assert_eq!(f.format_date(&en, date), "12/25/2026");
    assert_eq!(f.format_date(&zh, date), "2026年12月25日");
    assert_eq!(f.format_date(&de, date), "25.12.2026");
    assert_eq!(
        f.format_datetime(&zh, DateTimeParts::new(date, 9, 5, 3)),
        "2026年12月25日 09:05:03"
    );

    assert_eq!(
        f.format_relative_time(&en, -3, RelativeTimeUnit::Minute),
        "3 minutes ago"
    );
    assert_eq!(
        f.format_relative_time(&en, 2, RelativeTimeUnit::Day),
        "in 2 days"
    );
    assert_eq!(
        f.format_relative_time(&zh, -3, RelativeTimeUnit::Minute),
        "3 分钟前"
    );
    assert_eq!(
        f.format_relative_time(&de, -3, RelativeTimeUnit::Minute),
        "vor 3 Minuten"
    );

    assert_eq!(
        f.format_list(&en, &["A", "B", "C"], ListStyle::And),
        "A, B, and C"
    );
    assert_eq!(
        f.format_list(&zh, &["甲", "乙", "丙"], ListStyle::And),
        "甲、乙和丙"
    );
}

#[cfg(feature = "icu4x")]
#[test]
fn icu4x_formatter_supports_cldr_decimals_and_locale_allow_list_trimming() {
    use super::Icu4xLocaleFormatter;

    let fmt = Icu4xLocaleFormatter::with_allowed_locales(["en", "de", "zh"]);
    let en = LocaleId::new("en-US");
    let de = LocaleId::new("de-DE");
    let zh = LocaleId::new("zh-CN");
    let ar = LocaleId::new("ar-SA");

    assert_eq!(fmt.format_decimal(&en, 12345.67, 2), "12,345.67");
    assert_eq!(fmt.format_decimal(&de, 12345.67, 2), "12.345,67");
    assert_eq!(fmt.format_decimal(&zh, 12345.67, 2), "12,345.67");
    // Unlisted locale gracefully falls back without panicking.
    assert!(!fmt.format_decimal(&ar, 42.5, 1).is_empty());
}
