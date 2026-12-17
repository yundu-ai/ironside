use roxmltree::Node;
use svgtypes::PathParser;

use super::SvgParseError;
use super::style::{parse_f32_length, parse_non_negative_length};

pub(super) fn is_common_allowed_attr(name: &str) -> bool {
    matches!(
        name,
        "id" | "aria-label"
            | "data-label"
            | "fill"
            | "fill-opacity"
            | "stroke"
            | "stroke-opacity"
            | "stroke-width"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "font-size"
    )
}

pub(super) fn parse_svg_points(raw: &str, element: &str) -> Result<Vec<[f32; 2]>, SvgParseError> {
    let mut points = Vec::new();
    for (x, y) in svgtypes::PointsParser::from(raw.trim()) {
        let (xf, yf) = (x as f32, y as f32);
        if !xf.is_finite() || !yf.is_finite() {
            return Err(SvgParseError::InvalidAttribute {
                element: element.to_string(),
                attribute: "points".to_string(),
                reason: "point coordinates must be finite".into(),
            });
        }
        points.push([xf, yf]);
    }
    if points.len() < 2 {
        return Err(SvgParseError::InvalidAttribute {
            element: element.to_string(),
            attribute: "points".to_string(),
            reason: "expected at least 2 coordinate pairs".into(),
        });
    }
    Ok(points)
}

pub(super) fn check_forbidden_element(node: Node<'_, '_>) -> Result<(), SvgParseError> {
    let name = node.tag_name().name();
    match name {
        "script" => Err(SvgParseError::ForbiddenElement {
            element: "script".into(),
            reason: "script execution inside SVG is forbidden".into(),
        }),
        "foreignObject" => Err(SvgParseError::ForbiddenElement {
            element: "foreignObject".into(),
            reason: "embedded HTML/foreignObject inside SVG is forbidden".into(),
        }),
        "image" => {
            let has_external_ref = node
                .attributes()
                .any(|attr| attr.name() == "href" && !attr.value().trim().is_empty());
            if has_external_ref {
                Err(SvgParseError::ForbiddenElement {
                    element: "image".into(),
                    reason: "external `<image>` references inside SVG are forbidden".into(),
                })
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

pub(super) fn scan_subtree_for_forbidden(
    node: Node<'_, '_>,
    depth: usize,
    max_depth: usize,
) -> Result<(), SvgParseError> {
    if depth > max_depth {
        return Err(SvgParseError::LimitExceeded {
            kind: "max_depth",
            limit: max_depth,
        });
    }
    for child in node.children().filter(Node::is_element) {
        check_forbidden_element(child)?;
        scan_subtree_for_forbidden(child, depth + 1, max_depth)?;
    }
    Ok(())
}

pub(super) fn validate_path_data(d: &str) -> Result<(), SvgParseError> {
    let trimmed = d.trim();
    if trimmed.is_empty() {
        return Err(SvgParseError::InvalidPathData {
            reason: "path `d` attribute must not be empty".into(),
        });
    }
    let mut count = 0usize;
    for segment in PathParser::from(trimmed) {
        segment.map_err(|err| SvgParseError::InvalidPathData {
            reason: err.to_string(),
        })?;
        count += 1;
    }
    if count == 0 {
        return Err(SvgParseError::InvalidPathData {
            reason: "path `d` produced zero path commands".into(),
        });
    }
    Ok(())
}

pub(super) fn parse_opt_f32(
    node: Node<'_, '_>,
    element: &str,
    attribute: &str,
    default: f32,
) -> Result<f32, SvgParseError> {
    match node.attribute(attribute) {
        Some(raw) => parse_f32_length(raw, element, attribute),
        None => Ok(default),
    }
}

pub(super) fn parse_req_non_negative(
    node: Node<'_, '_>,
    element: &str,
    attribute: &str,
) -> Result<f32, SvgParseError> {
    let raw = node
        .attribute(attribute)
        .ok_or_else(|| SvgParseError::InvalidAttribute {
            element: element.into(),
            attribute: attribute.into(),
            reason: format!("missing required `{attribute}` attribute"),
        })?;
    parse_non_negative_length(raw, element, attribute)
}

pub(super) fn non_empty_attr(node: Node<'_, '_>, attr: &str) -> Option<String> {
    node.attribute(attr)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToString::to_string)
}

pub(super) fn extract_direct_child_text(node: Node<'_, '_>, tag: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == tag)
        .and_then(|child| {
            let text = collect_plain_text(child);
            (!text.is_empty()).then_some(text)
        })
}

pub(super) fn extract_primitive_label(node: Node<'_, '_>) -> Option<String> {
    non_empty_attr(node, "aria-label")
        .or_else(|| non_empty_attr(node, "data-label"))
        .or_else(|| extract_direct_child_text(node, "title"))
        .or_else(|| non_empty_attr(node, "id"))
}

fn collect_plain_text(node: Node<'_, '_>) -> String {
    let mut out = String::new();
    for desc in node.descendants().filter(Node::is_text) {
        if let Some(t) = desc.text() {
            out.push_str(t);
        }
    }
    out.trim().to_string()
}

pub(super) fn collect_text_content(node: Node<'_, '_>) -> String {
    let mut out = String::new();
    for child in node.children() {
        if let Some(t) = child.text() {
            out.push_str(t);
        } else if child.is_element() {
            let name = child.tag_name().name();
            if name != "title" && name != "desc" {
                out.push_str(&collect_text_content(child));
            }
        }
    }
    out.trim().to_string()
}
