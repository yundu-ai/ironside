use std::str::FromStr;

use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};
use roxmltree::{Document, Node, ParsingOptions};
use svgtypes::{PathParser, ViewBox};

use super::style::{
    InheritedStyle, parse_f32_length, parse_non_negative_length, parse_positive_length,
};
use super::{SvgParseError, SvgParseOptions, SvgParseResult, SvgUnsupportedPolicy, SvgWarning};

/// Parses an SVG document into `VectorGraphicData` using default strict options.
pub fn svg_to_vector_graphic(input: &str) -> Result<SvgParseResult, SvgParseError> {
    parse_svg(input, &SvgParseOptions::default())
}

/// Deterministically parses an SVG document into `VectorGraphicData` under `options`,
/// unconditionally rejecting DTDs, scripts, `foreignObject`, and external `<image>` references.
pub fn parse_svg(input: &str, options: &SvgParseOptions) -> Result<SvgParseResult, SvgParseError> {
    if input.len() > options.max_bytes {
        return Err(SvgParseError::LimitExceeded {
            kind: "max_bytes",
            limit: options.max_bytes,
        });
    }

    let doc = Document::parse_with_options(
        input,
        ParsingOptions {
            allow_dtd: false,
            ..ParsingOptions::default()
        },
    )
    .map_err(map_xml_error)?;

    let root = doc.root_element();
    let root_name = root.tag_name().name();
    if root_name != "svg" {
        return Err(SvgParseError::InvalidRoot {
            found: root_name.to_string(),
        });
    }

    let mut ctx = ParserCtx {
        options,
        primitives: Vec::new(),
        warnings: Vec::new(),
    };

    ctx.check_attributes(root, &["viewBox", "width", "height", "version", "role"])?;
    let view_box = parse_root_view_box(root)?;
    let title = extract_direct_child_text(root, "title")
        .or_else(|| non_empty_attr(root, "aria-label"))
        .or_else(|| non_empty_attr(root, "id"))
        .unwrap_or_else(|| "Untitled".to_string());
    let description = extract_direct_child_text(root, "desc");
    let root_style = InheritedStyle::default().merge_from_node(root, "svg")?;

    for child in root.children().filter(Node::is_element) {
        let name = child.tag_name().name();
        if name == "title" || name == "desc" {
            continue;
        }
        ctx.visit_element(child, root_style, 1)?;
    }

    Ok(SvgParseResult {
        graphic: VectorGraphicData {
            title,
            description,
            view_box,
            primitives: ctx.primitives,
        },
        warnings: ctx.warnings,
    })
}

fn map_xml_error(err: roxmltree::Error) -> SvgParseError {
    if matches!(err, roxmltree::Error::DtdDetected) {
        SvgParseError::ForbiddenElement {
            element: "DOCTYPE".to_string(),
            reason: "XML DTD and entity expansion are unconditionally forbidden".to_string(),
        }
    } else {
        SvgParseError::XmlError {
            message: err.to_string(),
        }
    }
}

fn parse_root_view_box(root: Node<'_, '_>) -> Result<[f32; 4], SvgParseError> {
    if let Some(raw) = root.attribute("viewBox") {
        let vb = ViewBox::from_str(raw.trim()).map_err(|err| SvgParseError::InvalidAttribute {
            element: "svg".into(),
            attribute: "viewBox".into(),
            reason: err.to_string(),
        })?;
        let vals = [vb.x as f32, vb.y as f32, vb.w as f32, vb.h as f32];
        if vals.iter().all(|v| v.is_finite()) && vals[2] > 0.0 && vals[3] > 0.0 {
            return Ok(vals);
        }
        return Err(SvgParseError::InvalidAttribute {
            element: "svg".into(),
            attribute: "viewBox".into(),
            reason: "viewBox must have finite coordinates and positive width/height".into(),
        });
    }

    if let (Some(w_raw), Some(h_raw)) = (root.attribute("width"), root.attribute("height")) {
        let w = parse_positive_length(w_raw, "svg", "width")?;
        let h = parse_positive_length(h_raw, "svg", "height")?;
        return Ok([0.0, 0.0, w, h]);
    }

    Err(SvgParseError::MissingViewBox)
}

struct ParserCtx<'a> {
    options: &'a SvgParseOptions,
    primitives: Vec<VectorPrimitive>,
    warnings: Vec<SvgWarning>,
}

impl ParserCtx<'_> {
    fn visit_element(
        &mut self,
        node: Node<'_, '_>,
        inherited: InheritedStyle,
        depth: usize,
    ) -> Result<(), SvgParseError> {
        if depth > self.options.max_depth {
            return Err(SvgParseError::LimitExceeded {
                kind: "max_depth",
                limit: self.options.max_depth,
            });
        }

        let name = node.tag_name().name();
        check_forbidden_element(node)?;

        match name {
            "g" => {
                self.check_attributes(node, &["role"])?;
                let style = inherited.merge_from_node(node, "g")?;
                for child in node.children().filter(Node::is_element) {
                    let child_name = child.tag_name().name();
                    if child_name == "title" || child_name == "desc" {
                        continue;
                    }
                    self.visit_element(child, style, depth + 1)?;
                }
                Ok(())
            }
            "rect" => {
                self.check_attributes(node, &["x", "y", "width", "height"])?;
                let style = inherited.merge_from_node(node, "rect")?;
                let x = parse_opt_f32(node, "rect", "x", 0.0)?;
                let y = parse_opt_f32(node, "rect", "y", 0.0)?;
                let width = parse_req_non_negative(node, "rect", "width")?;
                let height = parse_req_non_negative(node, "rect", "height")?;
                let stroke = style.resolve_stroke();
                let fill = style.resolve_fill(stroke.is_some());
                let label = extract_primitive_label(node);
                self.push_primitive(VectorPrimitive::Rect {
                    x,
                    y,
                    width,
                    height,
                    fill,
                    stroke,
                    stroke_width: style.stroke_width,
                    label,
                })
            }
            "circle" => {
                self.check_attributes(node, &["cx", "cy", "r"])?;
                let style = inherited.merge_from_node(node, "circle")?;
                let cx = parse_opt_f32(node, "circle", "cx", 0.0)?;
                let cy = parse_opt_f32(node, "circle", "cy", 0.0)?;
                let r = parse_req_non_negative(node, "circle", "r")?;
                let stroke = style.resolve_stroke();
                let fill = style.resolve_fill(stroke.is_some());
                let label = extract_primitive_label(node);
                self.push_primitive(VectorPrimitive::Circle {
                    cx,
                    cy,
                    r,
                    fill,
                    stroke,
                    stroke_width: style.stroke_width,
                    label,
                })
            }
            "line" => {
                self.check_attributes(node, &["x1", "y1", "x2", "y2"])?;
                let style = inherited.merge_from_node(node, "line")?;
                let x1 = parse_opt_f32(node, "line", "x1", 0.0)?;
                let y1 = parse_opt_f32(node, "line", "y1", 0.0)?;
                let x2 = parse_opt_f32(node, "line", "x2", 0.0)?;
                let y2 = parse_opt_f32(node, "line", "y2", 0.0)?;
                let stroke = style.resolve_stroke();
                let label = extract_primitive_label(node);
                self.push_primitive(VectorPrimitive::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    stroke,
                    stroke_width: style.stroke_width,
                    label,
                })
            }
            "path" => {
                self.check_attributes(node, &["d"])?;
                let style = inherited.merge_from_node(node, "path")?;
                let d = node
                    .attribute("d")
                    .ok_or_else(|| SvgParseError::InvalidAttribute {
                        element: "path".into(),
                        attribute: "d".into(),
                        reason: "missing required `d` attribute".into(),
                    })?;
                validate_path_data(d)?;
                let stroke = style.resolve_stroke();
                let fill = style.resolve_fill(stroke.is_some());
                let label = extract_primitive_label(node);
                self.push_primitive(VectorPrimitive::Path {
                    d: d.trim().to_string(),
                    fill,
                    stroke,
                    stroke_width: style.stroke_width,
                    label,
                })
            }
            "text" => {
                self.check_attributes(node, &["x", "y"])?;
                let style = inherited.merge_from_node(node, "text")?;
                let x = parse_opt_f32(node, "text", "x", 0.0)?;
                let y = parse_opt_f32(node, "text", "y", 0.0)?;
                let content = collect_text_content(node);
                let fill = style.resolve_fill(false);
                self.push_primitive(VectorPrimitive::Text {
                    x,
                    y,
                    content,
                    fill,
                    font_size: style.font_size,
                })
            }
            "title" | "desc" => Ok(()),
            other => {
                scan_subtree_for_forbidden(node, depth, self.options.max_depth)?;
                match self.options.unsupported_policy {
                    SvgUnsupportedPolicy::Strict => Err(SvgParseError::UnsupportedElement {
                        element: other.to_string(),
                    }),
                    SvgUnsupportedPolicy::SkipWithWarnings => {
                        self.warnings.push(SvgWarning {
                            element: other.to_string(),
                            attribute: None,
                            message: format!("skipped unsupported SVG element `<{other}>`"),
                        });
                        Ok(())
                    }
                }
            }
        }
    }

    fn push_primitive(&mut self, primitive: VectorPrimitive) -> Result<(), SvgParseError> {
        if self.primitives.len() >= self.options.max_primitives {
            return Err(SvgParseError::LimitExceeded {
                kind: "max_primitives",
                limit: self.options.max_primitives,
            });
        }
        self.primitives.push(primitive);
        Ok(())
    }

    fn check_attributes(
        &mut self,
        node: Node<'_, '_>,
        element_allowed: &[&str],
    ) -> Result<(), SvgParseError> {
        let element = node.tag_name().name();
        for attr in node.attributes() {
            let attr_name = attr.name();
            if is_common_allowed_attr(attr_name) || element_allowed.contains(&attr_name) {
                continue;
            }
            if attr_name.len() > 2 && attr_name[..2].eq_ignore_ascii_case("on") {
                return Err(SvgParseError::ForbiddenElement {
                    element: element.to_string(),
                    reason: format!("inline event handler attribute `{attr_name}` is forbidden"),
                });
            }
            match self.options.unsupported_policy {
                SvgUnsupportedPolicy::Strict => {
                    return Err(SvgParseError::UnsupportedAttribute {
                        element: element.to_string(),
                        attribute: attr_name.to_string(),
                    });
                }
                SvgUnsupportedPolicy::SkipWithWarnings => {
                    self.warnings.push(SvgWarning {
                        element: element.to_string(),
                        attribute: Some(attr_name.to_string()),
                        message: format!(
                            "ignored unsupported attribute `{attr_name}` on `<{element}>`"
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

fn is_common_allowed_attr(name: &str) -> bool {
    matches!(
        name,
        "id" | "aria-label"
            | "data-label"
            | "fill"
            | "fill-opacity"
            | "stroke"
            | "stroke-opacity"
            | "stroke-width"
            | "font-size"
    )
}

fn check_forbidden_element(node: Node<'_, '_>) -> Result<(), SvgParseError> {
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

fn scan_subtree_for_forbidden(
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

fn validate_path_data(d: &str) -> Result<(), SvgParseError> {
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

fn parse_opt_f32(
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

fn parse_req_non_negative(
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

fn non_empty_attr(node: Node<'_, '_>, attr: &str) -> Option<String> {
    node.attribute(attr)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToString::to_string)
}

fn extract_direct_child_text(node: Node<'_, '_>, tag: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == tag)
        .and_then(|child| {
            let text = collect_plain_text(child);
            (!text.is_empty()).then_some(text)
        })
}

fn extract_primitive_label(node: Node<'_, '_>) -> Option<String> {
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

fn collect_text_content(node: Node<'_, '_>) -> String {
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
