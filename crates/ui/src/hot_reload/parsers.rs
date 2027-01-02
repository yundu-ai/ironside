//! Fault-isolated parsers and format validators for Level 1 theme, i18n, and vector/image assets.

use std::collections::BTreeMap;
use std::path::Path;

use ironside_core::i18n::{I18nBundle, LocaleId, MessageCatalog, MessageTemplate, PluralForms};
use ironside_core::style::Color;
use ironside_core::theme::ThemeTokens;
use serde::Deserialize;

/// Validated payload for a hot-reloaded vector or raster asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetPayload {
    Svg(String),
    Raster {
        mime: &'static str,
        bytes: Vec<u8>,
        content_hash: u64,
    },
    Raw {
        bytes: Vec<u8>,
        content_hash: u64,
    },
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum JsonColor {
    Hex(String),
    RgbaObj { r: u8, g: u8, b: u8, a: Option<u8> },
    RgbTuple([u8; 3]),
    RgbaTuple([u8; 4]),
}

impl JsonColor {
    fn into_color(self) -> Result<Color, String> {
        match self {
            Self::Hex(raw) => parse_hex_color(&raw),
            Self::RgbaObj { r, g, b, a } => Ok(Color::rgba(r, g, b, a.unwrap_or(255))),
            Self::RgbTuple([r, g, b]) => Ok(Color::rgb(r, g, b)),
            Self::RgbaTuple([r, g, b, a]) => Ok(Color::rgba(r, g, b, a)),
        }
    }
}

fn parse_hex_color(raw: &str) -> Result<Color, String> {
    let hex = raw
        .strip_prefix('#')
        .ok_or_else(|| format!("hex color `{raw}` must start with `#`"))?;
    let byte = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16).map_err(|_| format!("invalid hex color `{raw}`"))
    };
    match hex.len() {
        6 => Ok(Color::rgb(byte(0..2)?, byte(2..4)?, byte(4..6)?)),
        8 => Ok(Color::rgba(
            byte(0..2)?,
            byte(2..4)?,
            byte(4..6)?,
            byte(6..8)?,
        )),
        _ => Err(format!(
            "hex color `{raw}` must be `#RRGGBB` or `#RRGGBBAA`"
        )),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeTokensPatch {
    base: Option<String>,
    surface_canvas: Option<JsonColor>,
    surface_panel: Option<JsonColor>,
    surface_control: Option<JsonColor>,
    surface_popup: Option<JsonColor>,
    text_primary: Option<JsonColor>,
    text_muted: Option<JsonColor>,
    text_title: Option<JsonColor>,
    text_on_accent: Option<JsonColor>,
    border_normal: Option<JsonColor>,
    border_focus: Option<JsonColor>,
    accent_primary: Option<JsonColor>,
    accent_hover: Option<JsonColor>,
    accent_active: Option<JsonColor>,
    status_success: Option<JsonColor>,
    status_warning: Option<JsonColor>,
    status_danger: Option<JsonColor>,
    disabled_bg: Option<JsonColor>,
}

pub(crate) fn parse_theme_tokens_json(
    bytes: &[u8],
    fallback: ThemeTokens,
) -> Result<ThemeTokens, String> {
    let patch: ThemeTokensPatch =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid theme JSON: {e}"))?;
    let mut out = match patch.base.as_deref() {
        None => fallback,
        Some("dark") => ThemeTokens::dark(),
        Some("light") => ThemeTokens::light(),
        Some(other) => {
            return Err(format!(
                "unsupported theme `base`: `{other}` (expected `dark` or `light`)"
            ));
        }
    };
    macro_rules! apply_field {
        ($field:ident) => {
            if let Some(c) = patch.$field {
                out.$field = c.into_color()?;
            }
        };
    }
    apply_field!(surface_canvas);
    apply_field!(surface_panel);
    apply_field!(surface_control);
    apply_field!(surface_popup);
    apply_field!(text_primary);
    apply_field!(text_muted);
    apply_field!(text_title);
    apply_field!(text_on_accent);
    apply_field!(border_normal);
    apply_field!(border_focus);
    apply_field!(accent_primary);
    apply_field!(accent_hover);
    apply_field!(accent_active);
    apply_field!(status_success);
    apply_field!(status_warning);
    apply_field!(status_danger);
    apply_field!(disabled_bg);
    Ok(out)
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum JsonMessageEntry {
    Simple(String),
    Plural(JsonPluralEntry),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonPluralEntry {
    zero: Option<String>,
    one: Option<String>,
    two: Option<String>,
    few: Option<String>,
    many: Option<String>,
    other: String,
}

impl JsonMessageEntry {
    fn into_template(self) -> MessageTemplate {
        match self {
            Self::Simple(s) => MessageTemplate::simple(s),
            Self::Plural(p) => MessageTemplate::plural_forms(PluralForms {
                zero: p.zero,
                one: p.one,
                two: p.two,
                few: p.few,
                many: p.many,
                other: p.other,
            }),
        }
    }
}

pub(crate) fn parse_i18n_json(
    bytes: &[u8],
    default_locale: Option<&LocaleId>,
) -> Result<I18nBundle, String> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid i18n JSON: {e}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "i18n JSON root must be an object".to_string())?;

    if let Some(locales_val) = obj.get("locales") {
        let locales_map: BTreeMap<String, BTreeMap<String, JsonMessageEntry>> =
            serde_json::from_value(locales_val.clone())
                .map_err(|e| format!("invalid `locales` map in i18n JSON: {e}"))?;
        let fallback = obj
            .get("fallback_locale")
            .and_then(serde_json::Value::as_str)
            .map(LocaleId::new)
            .unwrap_or_default();
        let mut bundle = I18nBundle::new().with_fallback(fallback);
        for (loc, entries) in locales_map {
            bundle.add_catalog(catalog_from_map(LocaleId::new(loc), entries));
        }
        return Ok(bundle);
    }

    if let (Some(loc_val), Some(msgs_val)) = (obj.get("locale"), obj.get("messages")) {
        let loc_str = loc_val
            .as_str()
            .ok_or_else(|| "i18n `locale` field must be a string".to_string())?;
        let entries: BTreeMap<String, JsonMessageEntry> = serde_json::from_value(msgs_val.clone())
            .map_err(|e| format!("invalid `messages` object in i18n JSON: {e}"))?;
        let mut bundle = I18nBundle::new();
        bundle.add_catalog(catalog_from_map(LocaleId::new(loc_str), entries));
        return Ok(bundle);
    }

    let locale = default_locale.cloned().unwrap_or_default();
    let entries: BTreeMap<String, JsonMessageEntry> = serde_json::from_value(value)
        .map_err(|e| format!("invalid flat i18n catalog JSON: {e}"))?;
    let mut bundle = I18nBundle::new();
    bundle.add_catalog(catalog_from_map(locale, entries));
    Ok(bundle)
}

fn catalog_from_map(
    locale: LocaleId,
    entries: BTreeMap<String, JsonMessageEntry>,
) -> MessageCatalog {
    let mut catalog = MessageCatalog::new(locale);
    for (k, v) in entries {
        catalog.insert(k, v.into_template());
    }
    catalog
}

pub(crate) fn merge_bundle(target: &mut I18nBundle, source: &I18nBundle) {
    if let Ok(val) = serde_json::to_value(source)
        && let Some(catalogs) = val.get("catalogs").and_then(serde_json::Value::as_object)
    {
        for raw_cat in catalogs.values() {
            if let Ok(cat) = serde_json::from_value::<MessageCatalog>(raw_cat.clone()) {
                target.add_catalog(cat);
            }
        }
    }
}

pub(crate) fn validate_asset_payload(
    path: &Path,
    bytes: Vec<u8>,
    content_hash: u64,
) -> Result<AssetPayload, String> {
    if bytes.is_empty() {
        return Err(format!("asset file `{}` is empty", path.display()));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    match ext.as_str() {
        "svg" => {
            let text = String::from_utf8(bytes)
                .map_err(|e| format!("SVG asset is not valid UTF-8: {e}"))?;
            let lower = text.to_ascii_lowercase();
            if !lower.contains("<svg") || !lower.contains("</svg>") {
                return Err("malformed SVG asset: missing `<svg` or `</svg>` tag".to_string());
            }
            Ok(AssetPayload::Svg(text))
        }
        "png" => {
            if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
                return Err(
                    "malformed PNG asset: invalid signature or truncated header".to_string()
                );
            }
            Ok(AssetPayload::Raster {
                mime: "image/png",
                bytes,
                content_hash,
            })
        }
        "jpg" | "jpeg" => {
            if bytes.len() < 4 || bytes[..3] != [0xFF, 0xD8, 0xFF] {
                return Err("malformed JPEG asset: invalid SOI signature".to_string());
            }
            Ok(AssetPayload::Raster {
                mime: "image/jpeg",
                bytes,
                content_hash,
            })
        }
        "gif" => {
            if bytes.len() < 13 || (&bytes[..6] != b"GIF87a" && &bytes[..6] != b"GIF89a") {
                return Err("malformed GIF asset: invalid header".to_string());
            }
            Ok(AssetPayload::Raster {
                mime: "image/gif",
                bytes,
                content_hash,
            })
        }
        "webp" => {
            if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
                return Err("malformed WebP asset: invalid RIFF/WEBP header".to_string());
            }
            Ok(AssetPayload::Raster {
                mime: "image/webp",
                bytes,
                content_hash,
            })
        }
        _ => Ok(AssetPayload::Raw {
            bytes,
            content_hash,
        }),
    }
}
