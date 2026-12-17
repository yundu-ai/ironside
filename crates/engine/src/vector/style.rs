use std::str::FromStr;

use ironside_core::semantic::{StrokeLineCap, StrokeLineJoin, VectorColor};
use ironside_core::style::Color;
use roxmltree::Node;

use super::SvgParseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Paint {
    Unset,
    None,
    CurrentColor,
    Color(Color),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct InheritedStyle {
    pub(super) fill: Paint,
    pub(super) fill_opacity: f32,
    pub(super) stroke: Paint,
    pub(super) stroke_opacity: f32,
    pub(super) stroke_width: Option<f32>,
    pub(super) stroke_linecap: Option<StrokeLineCap>,
    pub(super) stroke_linejoin: Option<StrokeLineJoin>,
    pub(super) font_size: Option<f32>,
}

impl Default for InheritedStyle {
    fn default() -> Self {
        Self {
            fill: Paint::Unset,
            fill_opacity: 1.0,
            stroke: Paint::Unset,
            stroke_opacity: 1.0,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            font_size: None,
        }
    }
}

impl InheritedStyle {
    pub(super) fn merge_from_node(
        self,
        node: Node<'_, '_>,
        element: &str,
    ) -> Result<Self, SvgParseError> {
        let mut next = self;

        if let Some(raw) = node.attribute("fill") {
            next.fill = parse_paint(raw, element, "fill")?;
        }
        if let Some(raw) = node.attribute("fill-opacity") {
            next.fill_opacity = parse_opacity(raw, element, "fill-opacity")?;
        }
        if let Some(raw) = node.attribute("stroke") {
            next.stroke = parse_paint(raw, element, "stroke")?;
        }
        if let Some(raw) = node.attribute("stroke-opacity") {
            next.stroke_opacity = parse_opacity(raw, element, "stroke-opacity")?;
        }
        if let Some(raw) = node.attribute("stroke-width") {
            let width = parse_non_negative_length(raw, element, "stroke-width")?;
            next.stroke_width = Some(width);
        }
        if let Some(raw) = node.attribute("stroke-linecap") {
            next.stroke_linecap = Some(parse_linecap(raw, element)?);
        }
        if let Some(raw) = node.attribute("stroke-linejoin") {
            next.stroke_linejoin = Some(parse_linejoin(raw, element)?);
        }
        if let Some(raw) = node.attribute("font-size") {
            let fs = parse_positive_length(raw, element, "font-size")?;
            next.font_size = Some(fs);
        }

        Ok(next)
    }

    pub(super) fn resolve_stroke(&self) -> Option<VectorColor> {
        match self.stroke {
            Paint::Color(c) => Some(VectorColor::fixed(apply_opacity(c, self.stroke_opacity))),
            Paint::CurrentColor => Some(VectorColor::current_color()),
            Paint::None | Paint::Unset => None,
        }
    }

    pub(super) fn resolve_fill(&self, has_stroke: bool) -> Option<VectorColor> {
        match self.fill {
            Paint::Color(c) => Some(VectorColor::fixed(apply_opacity(c, self.fill_opacity))),
            Paint::CurrentColor => Some(VectorColor::current_color()),
            Paint::None => None,
            Paint::Unset => {
                if has_stroke {
                    None
                } else {
                    Some(VectorColor::fixed(apply_opacity(
                        Color::black(),
                        self.fill_opacity,
                    )))
                }
            }
        }
    }
}

fn parse_linecap(raw: &str, element: &str) -> Result<StrokeLineCap, SvgParseError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "butt" => Ok(StrokeLineCap::Butt),
        "round" => Ok(StrokeLineCap::Round),
        "square" => Ok(StrokeLineCap::Square),
        other => Err(SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: "stroke-linecap".to_string(),
            reason: format!("invalid stroke-linecap `{other}`"),
        }),
    }
}

fn parse_linejoin(raw: &str, element: &str) -> Result<StrokeLineJoin, SvgParseError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "miter" => Ok(StrokeLineJoin::Miter),
        "round" => Ok(StrokeLineJoin::Round),
        "bevel" => Ok(StrokeLineJoin::Bevel),
        other => Err(SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: "stroke-linejoin".to_string(),
            reason: format!("invalid stroke-linejoin `{other}`"),
        }),
    }
}

pub(super) fn apply_opacity(color: Color, opacity: f32) -> Color {
    let alpha = (f32::from(color.a) * opacity.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8;
    Color::rgba(color.r, color.g, color.b, alpha)
}

pub(super) fn parse_paint(
    raw: &str,
    element: &str,
    attribute: &str,
) -> Result<Paint, SvgParseError> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Ok(Paint::None);
    }
    if trimmed.eq_ignore_ascii_case("currentcolor") {
        return Ok(Paint::CurrentColor);
    }
    if trimmed.eq_ignore_ascii_case("transparent") {
        return Ok(Paint::Color(Color::transparent()));
    }
    let color = parse_svg_color(trimmed).ok_or_else(|| SvgParseError::InvalidAttribute {
        element: element.to_string(),
        attribute: attribute.to_string(),
        reason: format!("invalid color `{trimmed}`"),
    })?;
    Ok(Paint::Color(color))
}

pub(super) fn parse_svg_color(input: &str) -> Option<Color> {
    let s = input.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let r = parse_hex_nibble(hex.as_bytes()[0])?;
                let g = parse_hex_nibble(hex.as_bytes()[1])?;
                let b = parse_hex_nibble(hex.as_bytes()[2])?;
                Some(Color::rgb(r * 17, g * 17, b * 17))
            }
            4 => {
                let r = parse_hex_nibble(hex.as_bytes()[0])?;
                let g = parse_hex_nibble(hex.as_bytes()[1])?;
                let b = parse_hex_nibble(hex.as_bytes()[2])?;
                let a = parse_hex_nibble(hex.as_bytes()[3])?;
                Some(Color::rgba(r * 17, g * 17, b * 17, a * 17))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Color::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                Some(Color::rgba(r, g, b, a))
            }
            _ => None,
        };
    }

    if let Some(inner) = strip_func_call(s, "rgba") {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 4 {
            let r = parse_rgb_channel(parts[0])?;
            let g = parse_rgb_channel(parts[1])?;
            let b = parse_rgb_channel(parts[2])?;
            let alpha_f: f32 = parts[3].parse().ok()?;
            if !alpha_f.is_finite() {
                return None;
            }
            let a = (alpha_f.clamp(0.0, 1.0) * 255.0).round() as u8;
            return Some(Color::rgba(r, g, b, a));
        }
        return None;
    }

    svgtypes::Color::from_str(s)
        .ok()
        .map(|c| Color::rgba(c.red, c.green, c.blue, c.alpha))
}

fn strip_func_call<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    let prefix_len = name.len();
    if input.len() <= prefix_len + 2 {
        return None;
    }
    if !input[..prefix_len].eq_ignore_ascii_case(name) {
        return None;
    }
    let rest = input[prefix_len..].trim();
    rest.strip_prefix('(')?.strip_suffix(')')
}

fn parse_rgb_channel(raw: &str) -> Option<u8> {
    if let Some(pct) = raw.strip_suffix('%') {
        let v: f32 = pct.trim().parse().ok()?;
        if !v.is_finite() {
            return None;
        }
        Some((v.clamp(0.0, 100.0) * 2.55).round() as u8)
    } else {
        let v: f32 = raw.parse().ok()?;
        if !v.is_finite() {
            return None;
        }
        Some(v.round().clamp(0.0, 255.0) as u8)
    }
}

fn parse_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(super) fn parse_opacity(
    raw: &str,
    element: &str,
    attribute: &str,
) -> Result<f32, SvgParseError> {
    let value: f32 = raw
        .trim()
        .parse()
        .map_err(|_| SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: attribute.to_string(),
            reason: format!("expected numeric opacity, got `{raw}`"),
        })?;
    if !value.is_finite() {
        return Err(SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: attribute.to_string(),
            reason: "opacity must be finite".into(),
        });
    }
    Ok(value.clamp(0.0, 1.0))
}

pub(super) fn parse_f32_length(
    raw: &str,
    element: &str,
    attribute: &str,
) -> Result<f32, SvgParseError> {
    let trimmed = raw.trim();
    let numeric = trimmed.strip_suffix("px").unwrap_or(trimmed).trim();
    let value: f32 = numeric
        .parse()
        .map_err(|_| SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: attribute.to_string(),
            reason: format!("expected numeric coordinate/length, got `{raw}`"),
        })?;
    if !value.is_finite() {
        return Err(SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: attribute.to_string(),
            reason: "value must be finite".into(),
        });
    }
    Ok(value)
}

pub(super) fn parse_non_negative_length(
    raw: &str,
    element: &str,
    attribute: &str,
) -> Result<f32, SvgParseError> {
    let value = parse_f32_length(raw, element, attribute)?;
    if value < 0.0 {
        return Err(SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: attribute.to_string(),
            reason: format!("expected non-negative value, got {value}"),
        });
    }
    Ok(value)
}

pub(super) fn parse_positive_length(
    raw: &str,
    element: &str,
    attribute: &str,
) -> Result<f32, SvgParseError> {
    let value = parse_f32_length(raw, element, attribute)?;
    if value <= 0.0 {
        return Err(SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: attribute.to_string(),
            reason: format!("expected positive value, got {value}"),
        });
    }
    Ok(value)
}
