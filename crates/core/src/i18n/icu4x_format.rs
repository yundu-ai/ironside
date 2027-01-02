//! Opt-in pure-Rust ICU4X decimal formatter behind `--features icu4x` (ADR-0040 §3).
//!
//! Supports explicit locale allow-listing so commercial apps can scope ICU4X formatting strictly
//! to their declared target locales while keeping default `ironside-core` builds completely free
//! of ICU data dependencies.

use std::collections::BTreeSet;

use fixed_decimal::{Decimal, FloatPrecision};
use icu_decimal::DecimalFormatter;
use icu_locale_core::Locale;

use super::LocaleId;
use super::format::{
    BuiltinLocaleFormatter, DateParts, DateTimeParts, ListStyle, LocaleFormatter, RelativeTimeUnit,
};

/// ICU4X-backed [`LocaleFormatter`] delegating CLDR decimal formatting to `icu_decimal` for
/// configured locales and falling back deterministically to [`BuiltinLocaleFormatter`].
#[derive(Debug, Clone, Default)]
pub struct Icu4xLocaleFormatter {
    allowed_languages: Option<BTreeSet<String>>,
    fallback: BuiltinLocaleFormatter,
}

impl Icu4xLocaleFormatter {
    /// Creates an ICU4X formatter accepting any BCP-47 locale tag supported by `icu_decimal`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Scopes ICU4X formatting strictly to an application's declared target locale list
    /// (e.g. `["en", "zh", "de", "ar"]`), falling back to [`BuiltinLocaleFormatter`] for others.
    pub fn with_allowed_locales(locales: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let allowed = locales
            .into_iter()
            .map(|tag| LocaleId::new(tag.as_ref()).language().to_string())
            .collect();
        Self {
            allowed_languages: Some(allowed),
            fallback: BuiltinLocaleFormatter::new(),
        }
    }

    fn is_locale_enabled(&self, locale: &LocaleId) -> bool {
        match &self.allowed_languages {
            Some(set) => set.contains(locale.language()),
            None => true,
        }
    }

    fn try_icu_decimal(
        &self,
        locale: &LocaleId,
        value: f64,
        fraction_digits: u8,
    ) -> Option<String> {
        if !self.is_locale_enabled(locale) || !value.is_finite() {
            return None;
        }
        let parsed: Locale = locale.as_str().parse().ok()?;
        let formatter = DecimalFormatter::try_new(parsed.into(), Default::default()).ok()?;
        let mut dec = Decimal::try_from_f64(value, FloatPrecision::RoundTrip).ok()?;
        dec.expand(-(i16::from(fraction_digits.min(8))));
        dec.pad_end(-(i16::from(fraction_digits.min(8))));
        Some(formatter.format(&dec).to_string())
    }
}

impl LocaleFormatter for Icu4xLocaleFormatter {
    fn format_decimal(&self, locale: &LocaleId, value: f64, fraction_digits: u8) -> String {
        self.try_icu_decimal(locale, value, fraction_digits)
            .unwrap_or_else(|| self.fallback.format_decimal(locale, value, fraction_digits))
    }

    fn format_currency(&self, locale: &LocaleId, amount: f64, currency_code: &str) -> String {
        let num = self.format_decimal(locale, amount, 2);
        let sym = match currency_code.to_ascii_uppercase().as_str() {
            "USD" => "$",
            "EUR" => "€",
            "GBP" => "£",
            "CNY" | "JPY" => "¥",
            _ => currency_code,
        };
        match locale.language() {
            "de" | "fr" | "es" | "ru" | "pl" | "ar" => format!("{num}\u{00A0}{sym}"),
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
        self.fallback.format_date(locale, date)
    }

    fn format_datetime(&self, locale: &LocaleId, dt: DateTimeParts) -> String {
        self.fallback.format_datetime(locale, dt)
    }

    fn format_relative_time(
        &self,
        locale: &LocaleId,
        value: i64,
        unit: RelativeTimeUnit,
    ) -> String {
        self.fallback.format_relative_time(locale, value, unit)
    }

    fn format_list(&self, locale: &LocaleId, items: &[&str], style: ListStyle) -> String {
        self.fallback.format_list(locale, items, style)
    }
}
