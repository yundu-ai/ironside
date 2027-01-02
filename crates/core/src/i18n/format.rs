//! Platform-agnostic locale-aware formatting protocol (`LocaleFormatter`) with a zero-dependency
//! deterministic [`BuiltinLocaleFormatter`] default and an opt-in pure-Rust ICU4X adapter
//! (`--features icu4x`, ADR-0040 §3).

use serde::{Deserialize, Serialize};

use super::LocaleId;

/// Calendar date components (Gregorian proleptic date).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateParts {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl DateParts {
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }
}

/// Calendar date + wall-clock time components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateTimeParts {
    pub date: DateParts,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl DateTimeParts {
    pub const fn new(date: DateParts, hour: u8, minute: u8, second: u8) -> Self {
        Self {
            date,
            hour,
            minute,
            second,
        }
    }
}

/// Unit for relative time formatting (e.g. "3 minutes ago", "in 2 days").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelativeTimeUnit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

/// Conjunction style for locale-aware list joining.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListStyle {
    #[default]
    And,
    Or,
    Unit,
}

/// Pure, deterministic formatting protocol covering numbers, currency, percentages, dates,
/// relative time, and list joining without forcing heavy ICU datasets into core binaries.
pub trait LocaleFormatter: Send + Sync {
    fn format_decimal(&self, locale: &LocaleId, value: f64, fraction_digits: u8) -> String;

    fn format_currency(&self, locale: &LocaleId, amount: f64, currency_code: &str) -> String;

    fn format_percent(&self, locale: &LocaleId, ratio: f64, fraction_digits: u8) -> String;

    fn format_date(&self, locale: &LocaleId, date: DateParts) -> String;

    fn format_datetime(&self, locale: &LocaleId, dt: DateTimeParts) -> String;

    fn format_relative_time(&self, locale: &LocaleId, value: i64, unit: RelativeTimeUnit)
    -> String;

    fn format_list(&self, locale: &LocaleId, items: &[&str], style: ListStyle) -> String;
}

/// Zero-dependency deterministic fallback formatter covering major global locale conventions
/// (`en-US`, `zh-CN`, `ja-JP`, `de-DE`, `fr-FR`, `ar-SA`, etc.).
#[derive(Debug, Clone, Copy, Default)]
pub struct BuiltinLocaleFormatter;

impl BuiltinLocaleFormatter {
    pub const fn new() -> Self {
        Self
    }
}

struct NumberSeparators {
    group: &'static str,
    decimal: &'static str,
    arabic_indic: bool,
}

fn separators_for(locale: &LocaleId) -> NumberSeparators {
    match locale.language() {
        "de" | "es" | "it" | "pt" | "nl" | "tr" | "vi" => NumberSeparators {
            group: ".",
            decimal: ",",
            arabic_indic: false,
        },
        "fr" | "ru" | "uk" | "pl" | "sv" | "fi" => NumberSeparators {
            group: "\u{202F}",
            decimal: ",",
            arabic_indic: false,
        },
        "ar" => NumberSeparators {
            group: "\u{066C}",
            decimal: "\u{066B}",
            arabic_indic: true,
        },
        _ => NumberSeparators {
            group: ",",
            decimal: ".",
            arabic_indic: false,
        },
    }
}

fn to_arabic_indic(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x0660 + (c as u32 - '0' as u32)).unwrap_or(c),
            other => other,
        })
        .collect()
}

pub(super) fn format_grouped_number(locale: &LocaleId, value: f64, fraction_digits: u8) -> String {
    let val = if value.is_finite() { value } else { 0.0 };
    let prec = usize::from(fraction_digits.min(8));
    let negative = val.is_sign_negative() && val != 0.0;
    let abs = val.abs();
    let formatted = format!("{abs:.prec$}");
    let (int_part, frac_part) = match formatted.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (formatted.as_str(), None),
    };

    let sep = separators_for(locale);
    let bytes = int_part.as_bytes();
    let mut grouped = String::with_capacity(bytes.len() + bytes.len() / 3 + 8);
    if negative {
        grouped.push('-');
    }
    for (idx, &b) in bytes.iter().enumerate() {
        let remaining = bytes.len() - idx;
        if idx > 0 && remaining % 3 == 0 {
            grouped.push_str(sep.group);
        }
        grouped.push(b as char);
    }
    if let Some(frac) = frac_part
        && prec > 0
    {
        grouped.push_str(sep.decimal);
        grouped.push_str(frac);
    }
    if sep.arabic_indic {
        to_arabic_indic(&grouped)
    } else {
        grouped
    }
}

fn currency_symbol_and_digits(code: &str) -> (&str, u8) {
    match code.to_ascii_uppercase().as_str() {
        "USD" => ("$", 2),
        "EUR" => ("€", 2),
        "GBP" => ("£", 2),
        "CNY" => ("¥", 2),
        "JPY" => ("¥", 0),
        "KRW" => ("₩", 0),
        "SAR" => ("SAR", 2),
        _ => (code, 2),
    }
}

impl LocaleFormatter for BuiltinLocaleFormatter {
    fn format_decimal(&self, locale: &LocaleId, value: f64, fraction_digits: u8) -> String {
        format_grouped_number(locale, value, fraction_digits)
    }

    fn format_currency(&self, locale: &LocaleId, amount: f64, currency_code: &str) -> String {
        let (sym, digits) = currency_symbol_and_digits(currency_code);
        let num = self.format_decimal(locale, amount, digits);
        match locale.language() {
            "de" | "fr" | "es" | "ru" | "pl" => format!("{num}\u{00A0}{sym}"),
            "ar" => format!("{num}\u{00A0}{sym}"),
            _ => format!("{sym}{num}"),
        }
    }

    fn format_percent(&self, locale: &LocaleId, ratio: f64, fraction_digits: u8) -> String {
        let pct = self.format_decimal(locale, ratio * 100.0, fraction_digits);
        match locale.language() {
            "fr" | "de" => format!("{pct}\u{00A0}%"),
            "ar" => format!("{pct}\u{066A}"),
            _ => format!("{pct}%"),
        }
    }

    fn format_date(&self, locale: &LocaleId, date: DateParts) -> String {
        let (y, m, d) = (date.year, date.month.clamp(1, 12), date.day.clamp(1, 31));
        match locale.language() {
            "zh" | "ja" => format!("{y}年{m}月{d}日"),
            "ko" => format!("{y}년 {m}월 {d}일"),
            "de" | "ru" | "pl" => format!("{d:02}.{m:02}.{y:04}"),
            "fr" | "es" | "it" => format!("{d:02}/{m:02}/{y:04}"),
            "ar" => to_arabic_indic(&format!("{y:04}/{m:02}/{d:02}")),
            _ if locale.region() == Some("GB") => format!("{d:02}/{m:02}/{y:04}"),
            _ => format!("{m:02}/{d:02}/{y:04}"),
        }
    }

    fn format_datetime(&self, locale: &LocaleId, dt: DateTimeParts) -> String {
        let date = self.format_date(locale, dt.date);
        let time = format!(
            "{:02}:{:02}:{:02}",
            dt.hour.min(23),
            dt.minute.min(59),
            dt.second.min(59)
        );
        let time = if locale.language() == "ar" {
            to_arabic_indic(&time)
        } else {
            time
        };
        format!("{date} {time}")
    }

    fn format_relative_time(
        &self,
        locale: &LocaleId,
        value: i64,
        unit: RelativeTimeUnit,
    ) -> String {
        let abs = value.unsigned_abs();
        let past = value < 0;
        match locale.language() {
            "zh" => {
                let u = match unit {
                    RelativeTimeUnit::Second => "秒",
                    RelativeTimeUnit::Minute => "分钟",
                    RelativeTimeUnit::Hour => "小时",
                    RelativeTimeUnit::Day => "天",
                    RelativeTimeUnit::Week => "周",
                    RelativeTimeUnit::Month => "个月",
                    RelativeTimeUnit::Year => "年",
                };
                if past {
                    format!("{abs} {u}前")
                } else {
                    format!("{abs} {u}后")
                }
            }
            "de" => {
                let (sg, pl) = match unit {
                    RelativeTimeUnit::Second => ("Sekunde", "Sekunden"),
                    RelativeTimeUnit::Minute => ("Minute", "Minuten"),
                    RelativeTimeUnit::Hour => ("Stunde", "Stunden"),
                    RelativeTimeUnit::Day => ("Tag", "Tagen"),
                    RelativeTimeUnit::Week => ("Woche", "Wochen"),
                    RelativeTimeUnit::Month => ("Monat", "Monaten"),
                    RelativeTimeUnit::Year => ("Jahr", "Jahren"),
                };
                let label = if abs == 1 { sg } else { pl };
                if past {
                    format!("vor {abs} {label}")
                } else {
                    format!("in {abs} {label}")
                }
            }
            "ar" => {
                let u = match unit {
                    RelativeTimeUnit::Second => "ثانية",
                    RelativeTimeUnit::Minute => "دقيقة",
                    RelativeTimeUnit::Hour => "ساعة",
                    RelativeTimeUnit::Day => "يوم",
                    RelativeTimeUnit::Week => "أسبوع",
                    RelativeTimeUnit::Month => "شهر",
                    RelativeTimeUnit::Year => "سنة",
                };
                let digits = to_arabic_indic(&abs.to_string());
                if past {
                    format!("قبل {digits} {u}")
                } else {
                    format!("خلال {digits} {u}")
                }
            }
            _ => {
                let (sg, pl) = match unit {
                    RelativeTimeUnit::Second => ("second", "seconds"),
                    RelativeTimeUnit::Minute => ("minute", "minutes"),
                    RelativeTimeUnit::Hour => ("hour", "hours"),
                    RelativeTimeUnit::Day => ("day", "days"),
                    RelativeTimeUnit::Week => ("week", "weeks"),
                    RelativeTimeUnit::Month => ("month", "months"),
                    RelativeTimeUnit::Year => ("year", "years"),
                };
                let label = if abs == 1 { sg } else { pl };
                if past {
                    format!("{abs} {label} ago")
                } else {
                    format!("in {abs} {label}")
                }
            }
        }
    }

    fn format_list(&self, locale: &LocaleId, items: &[&str], style: ListStyle) -> String {
        match items {
            [] => String::new(),
            [only] => (*only).to_string(),
            [a, b] => match (locale.language(), style) {
                ("zh", ListStyle::And) => format!("{a}和{b}"),
                ("zh", ListStyle::Or) => format!("{a}或{b}"),
                ("zh", ListStyle::Unit) => format!("{a} {b}"),
                ("de", ListStyle::And) => format!("{a} und {b}"),
                ("de", ListStyle::Or) => format!("{a} oder {b}"),
                ("ar", ListStyle::And) => format!("{a} و{b}"),
                ("ar", ListStyle::Or) => format!("{a} أو {b}"),
                (_, ListStyle::And) => format!("{a} and {b}"),
                (_, ListStyle::Or) => format!("{a} or {b}"),
                (_, ListStyle::Unit) => format!("{a}, {b}"),
            },
            many => {
                let (head, last) = many.split_at(many.len() - 1);
                match (locale.language(), style) {
                    ("zh", ListStyle::And) => format!("{}和{}", head.join("、"), last[0]),
                    ("zh", ListStyle::Or) => format!("{}或{}", head.join("、"), last[0]),
                    ("zh", ListStyle::Unit) => many.join(" "),
                    ("de", ListStyle::And) => format!("{} und {}", head.join(", "), last[0]),
                    ("de", ListStyle::Or) => format!("{} oder {}", head.join(", "), last[0]),
                    ("ar", ListStyle::And) => format!("{} و{}", head.join("، "), last[0]),
                    ("ar", ListStyle::Or) => format!("{} أو {}", head.join("، "), last[0]),
                    (_, ListStyle::And) => format!("{}, and {}", head.join(", "), last[0]),
                    (_, ListStyle::Or) => format!("{}, or {}", head.join(", "), last[0]),
                    (_, ListStyle::Unit) => many.join(", "),
                }
            }
        }
    }
}
