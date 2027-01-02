//! Unicode CLDR 6-category cardinal pluralization primitives and language rule dispatch.

use serde::{Deserialize, Serialize};

use super::LocaleId;

/// Unicode CLDR cardinal pluralization category selected for integer counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl PluralCategory {
    /// Legacy locale-agnostic 3-category classifier kept for backward compatibility
    /// (`0 => Zero`, `±1 => One`, everything else => `Other`).
    pub const fn for_count(count: i64) -> Self {
        match count {
            0 => Self::Zero,
            1 | -1 => Self::One,
            _ => Self::Other,
        }
    }

    /// Classifies an integer `count` using Unicode CLDR cardinal plural rules
    /// dispatched by the normalized primary language subtag of `locale`.
    pub fn for_locale(locale: &LocaleId, count: i64) -> Self {
        cardinal_category(locale.language(), count)
    }
}

/// Configuration for Unicode CLDR 6-category plural message templates.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PluralForms {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zero: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub one: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub few: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub many: Option<String>,
    pub other: String,
}

impl PluralForms {
    /// Creates a new plural configuration with the required `other` fallback template.
    pub fn new(other: impl Into<String>) -> Self {
        Self {
            other: other.into(),
            ..Self::default()
        }
    }

    pub fn with_zero(mut self, text: impl Into<String>) -> Self {
        self.zero = Some(text.into());
        self
    }

    pub fn with_one(mut self, text: impl Into<String>) -> Self {
        self.one = Some(text.into());
        self
    }

    pub fn with_two(mut self, text: impl Into<String>) -> Self {
        self.two = Some(text.into());
        self
    }

    pub fn with_few(mut self, text: impl Into<String>) -> Self {
        self.few = Some(text.into());
        self
    }

    pub fn with_many(mut self, text: impl Into<String>) -> Self {
        self.many = Some(text.into());
        self
    }
}

/// Dispatches an integer `count` to its Unicode CLDR cardinal [`PluralCategory`] for a
/// normalized lowercase BCP-47 primary `language` subtag.
pub(super) fn cardinal_category(language: &str, count: i64) -> PluralCategory {
    let n = count.unsigned_abs();
    match language {
        // Languages without grammatical number inflection.
        "zh" | "ja" | "ko" | "vi" | "th" | "id" | "ms" => PluralCategory::Other,
        // French: 0 and 1 are One; non-zero multiples of 1_000_000 are Many (CLDR 38+).
        "fr" => french(n),
        // East Slavic (Russian, Ukrainian): One / Few / Many on mod 10 & mod 100.
        "ru" | "uk" => east_slavic(n),
        // Polish: only exact 1 is One; 2..=4 (except 12..=14) are Few; all other integers are Many.
        "pl" => polish(n),
        // Arabic: full 6-category CLDR cardinal rules.
        "ar" => arabic(n),
        // English, German, and default fallback: exact 1 is One; all other integers are Other.
        _ => one_or_other(n),
    }
}

const fn one_or_other(n: u64) -> PluralCategory {
    if n == 1 {
        PluralCategory::One
    } else {
        PluralCategory::Other
    }
}

const fn french(n: u64) -> PluralCategory {
    match n {
        0 | 1 => PluralCategory::One,
        _ if n % 1_000_000 == 0 => PluralCategory::Many,
        _ => PluralCategory::Other,
    }
}

const fn east_slavic(n: u64) -> PluralCategory {
    let mod10 = n % 10;
    let mod100 = n % 100;
    if mod10 == 1 && mod100 != 11 {
        PluralCategory::One
    } else if matches!(mod10, 2..=4) && !matches!(mod100, 12..=14) {
        PluralCategory::Few
    } else {
        PluralCategory::Many
    }
}

const fn polish(n: u64) -> PluralCategory {
    let mod10 = n % 10;
    let mod100 = n % 100;
    if n == 1 {
        PluralCategory::One
    } else if matches!(mod10, 2..=4) && !matches!(mod100, 12..=14) {
        PluralCategory::Few
    } else {
        PluralCategory::Many
    }
}

const fn arabic(n: u64) -> PluralCategory {
    match n {
        0 => PluralCategory::Zero,
        1 => PluralCategory::One,
        2 => PluralCategory::Two,
        _ => match n % 100 {
            3..=10 => PluralCategory::Few,
            11..=99 => PluralCategory::Many,
            _ => PluralCategory::Other,
        },
    }
}
