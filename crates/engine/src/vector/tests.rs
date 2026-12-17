use ironside_core::semantic::VectorPrimitive;
use ironside_core::style::Color;

use super::{
    SvgParseError, SvgParseOptions, SvgUnsupportedPolicy, parse_svg, svg_to_vector_graphic,
};

#[test]
fn parses_all_five_primitives_with_group_style_inheritance_and_colors() {
    let svg = r##"
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0, 0, 200, 100">
        <title>Latency Chart</title>
        <desc>P99 latency comparison</desc>
        <g fill="#ff0000" fill-opacity="0.5" stroke="rgb(0, 128, 255)" stroke-width="2" font-size="14">
            <rect x="10" y="20" width="40" height="60" aria-label="GPU Bar"/>
            <circle cx="90" cy="50" r="15" fill="#0f0" stroke="none">
                <title>Healthy Dot</title>
            </circle>
            <line x1="0" y1="90" x2="200" y2="90" stroke="yellow" stroke-opacity="0.5" stroke-width="3" id="baseline"/>
            <path d="M 120 20 L 160 20 L 140 70 Z" fill="#11223380" data-label="Triangle"/>
            <text x="12" y="16" fill="white" font-size="12px">1.2ms</text>
        </g>
    </svg>
    "##;

    let res = svg_to_vector_graphic(svg).expect("valid SVG parses");
    assert!(res.warnings.is_empty());
    let g = res.graphic;
    assert_eq!(g.title, "Latency Chart");
    assert_eq!(g.description.as_deref(), Some("P99 latency comparison"));
    assert_eq!(g.view_box, [0.0, 0.0, 200.0, 100.0]);
    assert_eq!(g.primitives.len(), 5);

    assert_eq!(
        g.primitives[0],
        VectorPrimitive::Rect {
            x: 10.0,
            y: 20.0,
            width: 40.0,
            height: 60.0,
            rx: None,
            ry: None,
            fill: Some(Color::rgba(255, 0, 0, 128).into()),
            stroke: Some(Color::rgb(0, 128, 255).into()),
            stroke_width: Some(2.0),
            stroke_linecap: None,
            stroke_linejoin: None,
            label: Some("GPU Bar".into()),
        }
    );
    assert_eq!(
        g.primitives[1],
        VectorPrimitive::Circle {
            cx: 90.0,
            cy: 50.0,
            r: 15.0,
            fill: Some(Color::rgba(0, 255, 0, 128).into()),
            stroke: None,
            stroke_width: Some(2.0),
            stroke_linecap: None,
            stroke_linejoin: None,
            label: Some("Healthy Dot".into()),
        }
    );
    assert_eq!(
        g.primitives[2],
        VectorPrimitive::Line {
            x1: 0.0,
            y1: 90.0,
            x2: 200.0,
            y2: 90.0,
            stroke: Some(Color::rgba(255, 255, 0, 128).into()),
            stroke_width: Some(3.0),
            stroke_linecap: None,
            stroke_linejoin: None,
            label: Some("baseline".into()),
        }
    );
    assert_eq!(
        g.primitives[3],
        VectorPrimitive::Path {
            d: "M 120 20 L 160 20 L 140 70 Z".into(),
            fill: Some(Color::rgba(0x11, 0x22, 0x33, 64).into()),
            stroke: Some(Color::rgb(0, 128, 255).into()),
            stroke_width: Some(2.0),
            stroke_linecap: None,
            stroke_linejoin: None,
            label: Some("Triangle".into()),
        }
    );
    assert_eq!(
        g.primitives[4],
        VectorPrimitive::Text {
            x: 12.0,
            y: 16.0,
            content: "1.2ms".into(),
            fill: Some(Color::rgba(255, 255, 255, 128).into()),
            font_size: Some(12.0),
        }
    );

    let res2 = svg_to_vector_graphic(svg).expect("deterministic re-parse");
    assert_eq!(
        serde_json::to_string(&g).unwrap(),
        serde_json::to_string(&res2.graphic).unwrap()
    );
}

#[test]
fn falls_back_to_width_height_and_title_fallbacks_when_viewbox_missing() {
    let svg = r##"<svg width="64px" height="32px" aria-label="Fallback Badge"><rect x="0" y="0" width="64" height="32"/></svg>"##;
    let res = svg_to_vector_graphic(svg).expect("width/height fallback");
    assert_eq!(res.graphic.view_box, [0.0, 0.0, 64.0, 32.0]);
    assert_eq!(res.graphic.title, "Fallback Badge");
    assert_eq!(
        res.graphic.primitives[0],
        VectorPrimitive::Rect {
            x: 0.0,
            y: 0.0,
            width: 64.0,
            height: 32.0,
            rx: None,
            ry: None,
            fill: Some(Color::black().into()),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }
    );

    let missing = r##"<svg><rect x="0" y="0" width="10" height="10"/></svg>"##;
    assert_eq!(
        svg_to_vector_graphic(missing),
        Err(SvgParseError::MissingViewBox)
    );
}

#[test]
fn rejects_negative_dimensions_and_malformed_path_data() {
    let neg_radius = r##"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="-4"/></svg>"##;
    assert!(matches!(
        svg_to_vector_graphic(neg_radius),
        Err(SvgParseError::InvalidAttribute {
            attribute,
            ..
        }) if attribute == "r"
    ));

    let bad_path = r##"<svg viewBox="0 0 20 20"><path d="M 10 nope"/></svg>"##;
    assert!(matches!(
        svg_to_vector_graphic(bad_path),
        Err(SvgParseError::InvalidPathData { .. })
    ));
}

#[test]
fn handles_strict_and_skip_with_warnings_policies() {
    let svg = r##"
    <svg viewBox="0 0 100 50">
        <title>Partial Icon</title>
        <desc>Retained under SkipWithWarnings</desc>
        <defs><linearGradient id="g1"/></defs>
        <g transform="translate(5 5)">
            <rect x="5" y="5" width="20" height="20" fill="#123456"/>
        </g>
        <filter id="blur"/>
    </svg>
    "##;

    assert!(matches!(
        svg_to_vector_graphic(svg),
        Err(SvgParseError::UnsupportedElement { element }) if element == "defs"
    ));

    let lenient = parse_svg(svg, &SvgParseOptions::skip_with_warnings()).expect("lenient parse");
    assert_eq!(lenient.graphic.title, "Partial Icon");
    assert_eq!(
        lenient.graphic.description.as_deref(),
        Some("Retained under SkipWithWarnings")
    );
    assert_eq!(lenient.graphic.primitives.len(), 1);
    assert_eq!(lenient.warnings.len(), 3);
    assert!(lenient.warnings.iter().any(|w| w.element == "defs"));
    assert!(
        lenient
            .warnings
            .iter()
            .any(|w| w.element == "g" && w.attribute.as_deref() == Some("transform"))
    );
    assert!(lenient.warnings.iter().any(|w| w.element == "filter"));
}

#[test]
fn unconditionally_rejects_forbidden_elements_dtd_and_resource_limits() {
    let lenient = SvgParseOptions {
        unsupported_policy: SvgUnsupportedPolicy::SkipWithWarnings,
        ..SvgParseOptions::default()
    };

    let script = r##"<svg viewBox="0 0 10 10"><script>alert(1)</script></svg>"##;
    assert!(matches!(
        parse_svg(script, &lenient),
        Err(SvgParseError::ForbiddenElement { element, .. }) if element == "script"
    ));

    let nested_script = r##"<svg viewBox="0 0 10 10"><defs><script>bad()</script></defs></svg>"##;
    assert!(matches!(
        parse_svg(nested_script, &lenient),
        Err(SvgParseError::ForbiddenElement { element, .. }) if element == "script"
    ));

    let foreign = r##"<svg viewBox="0 0 10 10"><foreignObject><div/></foreignObject></svg>"##;
    assert!(matches!(
        parse_svg(foreign, &lenient),
        Err(SvgParseError::ForbiddenElement { element, .. }) if element == "foreignObject"
    ));

    let ext_image =
        r##"<svg viewBox="0 0 10 10"><image href="https://evil.example/a.png"/></svg>"##;
    assert!(matches!(
        parse_svg(ext_image, &lenient),
        Err(SvgParseError::ForbiddenElement { element, .. }) if element == "image"
    ));

    let dtd = r##"<!DOCTYPE svg [ <!ENTITY xxe "boom"> ]><svg viewBox="0 0 10 10"/>"##;
    assert!(matches!(
        parse_svg(dtd, &lenient),
        Err(SvgParseError::ForbiddenElement { element, .. }) if element == "DOCTYPE"
    ));

    let tiny_limits = SvgParseOptions {
        unsupported_policy: SvgUnsupportedPolicy::Strict,
        max_bytes: 32,
        max_primitives: 1,
        max_depth: 1,
    };
    assert!(matches!(
        parse_svg(
            r##"<svg viewBox="0 0 10 10"><rect x="0" y="0" width="5" height="5"/></svg>"##,
            &tiny_limits
        ),
        Err(SvgParseError::LimitExceeded {
            kind: "max_bytes",
            ..
        })
    ));

    let prim_limit = SvgParseOptions {
        max_primitives: 1,
        ..SvgParseOptions::default()
    };
    assert!(matches!(
        parse_svg(
            r##"<svg viewBox="0 0 10 10"><rect x="0" y="0" width="2" height="2"/><circle cx="5" cy="5" r="2"/></svg>"##,
            &prim_limit
        ),
        Err(SvgParseError::LimitExceeded {
            kind: "max_primitives",
            ..
        })
    ));

    let depth_limit = SvgParseOptions {
        max_depth: 1,
        ..SvgParseOptions::default()
    };
    assert!(matches!(
        parse_svg(
            r##"<svg viewBox="0 0 10 10"><g><rect x="0" y="0" width="2" height="2"/></g></svg>"##,
            &depth_limit
        ),
        Err(SvgParseError::LimitExceeded {
            kind: "max_depth",
            ..
        })
    ));
}

#[test]
fn strict_imports_current_color_linecap_linejoin_rounded_rect_ellipse_polyline_and_polygon() {
    use ironside_core::semantic::{StrokeLineCap, StrokeLineJoin, VectorColor};

    let svg = r##"
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"
         stroke-linecap="round" stroke-linejoin="round" aria-label="Download Icon">
      <rect x="2" y="3" width="20" height="14" rx="2" ry="3"/>
      <ellipse cx="12" cy="10" rx="4" ry="2.5" fill="currentColor" stroke="none"/>
      <polyline points="7 10 12 15 17 10"/>
      <polygon points="12,2 15,8 9,8" fill="currentColor"/>
    </svg>
    "##;

    let res = svg_to_vector_graphic(svg).expect("strict icon subset must parse cleanly");
    assert!(res.warnings.is_empty());
    assert_eq!(res.graphic.primitives.len(), 4);

    assert_eq!(
        res.graphic.primitives[0],
        VectorPrimitive::Rect {
            x: 2.0,
            y: 3.0,
            width: 20.0,
            height: 14.0,
            rx: Some(2.0),
            ry: Some(3.0),
            fill: None,
            stroke: Some(VectorColor::current_color()),
            stroke_width: Some(2.0),
            stroke_linecap: Some(StrokeLineCap::Round),
            stroke_linejoin: Some(StrokeLineJoin::Round),
            label: None,
        }
    );
    assert_eq!(
        res.graphic.primitives[1],
        VectorPrimitive::Ellipse {
            cx: 12.0,
            cy: 10.0,
            rx: 4.0,
            ry: 2.5,
            fill: Some(VectorColor::current_color()),
            stroke: None,
            stroke_width: Some(2.0),
            stroke_linecap: Some(StrokeLineCap::Round),
            stroke_linejoin: Some(StrokeLineJoin::Round),
            label: None,
        }
    );
    assert_eq!(
        res.graphic.primitives[2],
        VectorPrimitive::Polyline {
            points: vec![[7.0, 10.0], [12.0, 15.0], [17.0, 10.0]],
            fill: None,
            stroke: Some(VectorColor::current_color()),
            stroke_width: Some(2.0),
            stroke_linecap: Some(StrokeLineCap::Round),
            stroke_linejoin: Some(StrokeLineJoin::Round),
            label: None,
        }
    );
    assert_eq!(
        res.graphic.primitives[3],
        VectorPrimitive::Polygon {
            points: vec![[12.0, 2.0], [15.0, 8.0], [9.0, 8.0]],
            fill: Some(VectorColor::current_color()),
            stroke: Some(VectorColor::current_color()),
            stroke_width: Some(2.0),
            stroke_linecap: Some(StrokeLineCap::Round),
            stroke_linejoin: Some(StrokeLineJoin::Round),
            label: None,
        }
    );
}
