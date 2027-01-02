use std::sync::Arc;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{Clip, DrawCall, ImageId, PathOp, RenderScene, SceneTextStyle};
use ironside_core::semantic::{
    StrokeLineCap, StrokeLineJoin, VectorColor, VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::{
    Border, BorderStyle, BoxShadow, Color, CornerRadii, LinearGradient, RadialGradient,
    TextModifiers,
};
use ironside_render_pdf::{
    MemoryImageProvider, MockPrintBridge, NativePrintBridge, PdfDocumentBytes, PdfDocumentMeta,
    PdfImageData, PdfImageEncoding, PdfPageSpec, PdfRenderer, PrintJobSpec, PrintMediaSize,
    PrintOutcome, SystemPrintBridge,
};

/// Parses the PDF `startxref` and `xref` table and asserts EVERY object offset points to the exact
/// byte start of `"{obj_num} 0 obj\n"`.
fn assert_exact_xref_offsets(doc: &PdfDocumentBytes) {
    let raw = String::from_utf8_lossy(&doc.bytes);
    assert!(doc.bytes.starts_with(b"%PDF-1.4\n"));
    assert!(raw.ends_with("%%EOF\n"));

    let startxref_pos = raw.rfind("startxref\n").expect("startxref present");
    let after_startxref = &raw[startxref_pos + "startxref\n".len()..];
    let xref_offset: usize = after_startxref
        .lines()
        .next()
        .expect("xref offset line")
        .trim()
        .parse()
        .expect("valid numeric xref offset");

    assert!(
        doc.bytes[xref_offset..].starts_with(b"xref\n"),
        "startxref offset {xref_offset} must land exactly on `xref\\n`"
    );

    let xref_str = String::from_utf8_lossy(&doc.bytes[xref_offset..]);
    let mut lines = xref_str.lines();
    assert_eq!(lines.next(), Some("xref"));
    let range_line = lines.next().expect("xref range line");
    let total: usize = range_line
        .split_whitespace()
        .nth(1)
        .expect("xref count")
        .parse()
        .expect("valid xref count");
    assert!(total >= 6, "expected at least 6 xref entries, got {total}");
    assert_eq!(lines.next(), Some("0000000000 65535 f "));

    for obj_num in 1..total {
        let entry = lines.next().expect("xref entry line");
        assert_eq!(
            entry.len(),
            19,
            "PDF xref entry must be 19 chars before LF: {entry:?}"
        );
        assert!(entry.ends_with(" 00000 n "));
        let off: usize = entry[..10].parse().expect("valid 10-digit offset");
        let expected_hdr = format!("{obj_num} 0 obj\n");
        assert!(
            doc.bytes[off..].starts_with(expected_hdr.as_bytes()),
            "object {obj_num} offset {off} did not start with `{expected_hdr}`"
        );
    }
}

#[test]
fn vector_pdf_renderer_produces_valid_multi_page_searchable_pdf_and_submits_to_print_bridge() {
    let mut page1 = RenderScene::new();
    page1.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(36.0, 36.0, 520.0, 80.0),
        color: Color::rgb(241, 245, 249),
        corner_radius: 10.0,
        border: Some(Border {
            width: 1.5,
            color: Color::rgb(37, 99, 235),
            style: BorderStyle::Solid,
        }),
    });
    page1.add_draw_call(DrawCall::Text {
        position: Point::new(52.0, 56.0),
        text: "Ironside Quarterly Revenue Report (Q4 2026)".to_string(),
        color: Color::rgb(15, 23, 42),
        font_size: 18.0,
    });
    page1.add_draw_call(DrawCall::Path {
        path: vec![
            PathOp::MoveTo(Point::new(36.0, 140.0)),
            PathOp::LineTo(Point::new(556.0, 140.0)),
        ],
        color: Color::rgb(148, 163, 184),
        stroke_width: 1.0,
    });

    let mut page2 = RenderScene::new();
    page2.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(36.0, 36.0, 500.0, 200.0),
        corner_radius: 0.0,
    }));
    page2.add_draw_call(DrawCall::Text {
        position: Point::new(48.0, 60.0),
        text: "Summary: 100% Vector Searchable Text".to_string(),
        color: Color::black(),
        font_size: 14.0,
    });
    page2.add_draw_call(DrawCall::PopClip);

    let renderer = PdfRenderer::new().with_meta(PdfDocumentMeta {
        title: Some("Q4 Report".to_string()),
        author: Some("Ironside".to_string()),
        creator: Some("Ironside PDF Test".to_string()),
    });
    let doc = renderer
        .render_document(&[
            PdfPageSpec::a4_portrait(&page1),
            PdfPageSpec::letter_portrait(&page2),
        ])
        .expect("render 2-page PDF");

    assert_eq!(doc.page_count, 2);
    assert_exact_xref_offsets(&doc);
    let raw = String::from_utf8_lossy(&doc.bytes);
    assert!(raw.contains("/Type /Catalog"));
    assert!(raw.contains("/Type /Pages"));
    assert!(raw.contains("/Count 2"));
    assert!(raw.contains("Ironside Quarterly Revenue Report \\(Q4 2026\\)"));
    assert!(raw.contains("Summary: 100% Vector Searchable Text"));

    let bridge = MockPrintBridge::new();
    let outcome = bridge
        .submit_pdf(&PrintJobSpec::new("Q4 Report"), &doc)
        .expect("print job submits cleanly");
    assert!(matches!(outcome, PrintOutcome::Submitted { pages: 2, .. }));
    assert_eq!(bridge.submitted_jobs().len(), 1);

    bridge.set_cancel_next(true);
    let cancelled = bridge
        .submit_pdf(&PrintJobSpec::new("Cancelled Job"), &doc)
        .unwrap();
    assert_eq!(cancelled, PrintOutcome::Cancelled);
}

#[test]
fn cjk_type0_utf16be_and_ascii_fonts_coexist_with_exact_xref() {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(40.0, 40.0),
        text: "ASCII Header".to_string(),
        color: Color::black(),
        font_size: 16.0,
    });
    scene.add_rich_styled_text(
        Point::new(40.0, 70.0),
        "fn main() {}",
        Color::rgb(30, 41, 59),
        12.0,
        TextModifiers::UNDERLINE,
        SceneTextStyle {
            font_family: Some("monospace".to_string()),
            ..SceneTextStyle::default()
        },
    );
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(40.0, 100.0),
        text: "财务报告".to_string(),
        color: Color::rgb(15, 23, 42),
        font_size: 18.0,
    });

    let doc = PdfRenderer::new()
        .with_meta(PdfDocumentMeta {
            title: Some("2026年度财务报告".to_string()),
            author: Some("Ironside 中文".to_string()),
            creator: None,
        })
        .render_document(&[PdfPageSpec::a4_portrait(&scene)])
        .expect("render CJK PDF");

    assert_exact_xref_offsets(&doc);
    let raw = String::from_utf8_lossy(&doc.bytes);
    assert!(raw.contains("/Subtype /Type0"));
    assert!(raw.contains("/BaseFont /STSong-Light"));
    assert!(raw.contains("/Encoding /UniGB-UCS2-H"));
    assert!(raw.contains("/CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >>"));
    // "ASCII Header" stays on /F1, code stays on /F2, "财务报告" switches to /F3 UTF-16BE hex.
    assert!(raw.contains("/F1 16.00 Tf"));
    assert!(raw.contains("(ASCII Header) Tj"));
    assert!(raw.contains("/F2 12.00 Tf"));
    assert!(raw.contains("/F3 18.00 Tf"));
    assert!(raw.contains("<8D2252A162A5544A> Tj"));
    // Non-ASCII /Info title uses UTF-16BE BOM.
    assert!(raw.contains("/Title <FEFF00320030003200365E745EA68D2252A162A5544A>"));
}

#[test]
fn rounded_corners_filled_stroked_paths_vector_graphics_transparency_gradients_and_images() {
    let mut page1 = RenderScene::new();

    // 1. Independent 4-corner rounded rect + rounded clip + dashed border + box shadow.
    page1.add_draw_call(DrawCall::BoxShadow {
        rect: Rect::new(40.0, 40.0, 200.0, 80.0),
        shadow: BoxShadow {
            offset_x: 0.0,
            offset_y: 4.0,
            blur_radius: 8.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 90),
        },
        corner_radius: 12.0,
    });
    let r_idx = page1.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(40.0, 40.0, 200.0, 80.0),
        color: Color::rgb(240, 249, 255),
        corner_radius: 0.0,
        border: Some(Border {
            width: 2.0,
            color: Color::rgb(2, 132, 199),
            style: BorderStyle::Dashed,
        }),
    });
    page1.set_corner_radii(
        r_idx,
        CornerRadii {
            top_left: 16.0,
            top_right: 0.0,
            bottom_right: 8.0,
            bottom_left: 4.0,
        },
    );
    page1.set_opacity(r_idx, 0.75);

    // 2. Rounded PushClip + PushLayer opacity.
    page1.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(40.0, 140.0, 220.0, 100.0),
        corner_radius: 12.0,
    }));
    page1.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(40.0, 140.0, 220.0, 100.0),
        opacity: 0.5,
        backdrop_blur: 0.0,
        corner_radius: 0.0,
    });

    // 3. Path with fill + stroke (`B`) and QuadraticCurveTo degree elevation.
    // P0=(10, 100), Q=(40, 10), P2=(70, 100) in UI coords -> on height=800 page:
    // P0=(10, 700), Q=(40, 790), P2=(70, 700)
    // C1 = (10 + 20, 700 + 60) = (30, 760), C2 = (70 - 20, 700 + 60) = (50, 760).
    page1.push_filled_path(
        vec![
            PathOp::MoveTo(Point::new(10.0, 100.0)),
            PathOp::QuadraticCurveTo {
                control: Point::new(40.0, 10.0),
                end: Point::new(70.0, 100.0),
            },
            PathOp::ClosePath,
        ],
        Some(Color::rgb(34, 197, 94)),
        Color::rgb(15, 23, 42),
        2.0,
    );
    page1.add_draw_call(DrawCall::PopLayer);
    page1.add_draw_call(DrawCall::PopClip);

    // 4. Multi-stop linear gradient + radial gradient.
    let g_idx = page1.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(40.0, 260.0, 240.0, 50.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(37, 99, 235),
            end: Color::rgb(16, 185, 129),
        },
        corner_radius: 8.0,
    });
    page1.set_gradient_stops(
        g_idx,
        vec![
            (0.0, Color::rgb(37, 99, 235)),
            (0.5, Color::rgb(139, 92, 246)),
            (1.0, Color::rgb(16, 185, 129)),
        ],
    );
    page1.add_draw_call(DrawCall::RadialGradientRect {
        rect: Rect::new(300.0, 260.0, 80.0, 80.0),
        gradient: RadialGradient::centered(Color::rgb(250, 204, 21), Color::rgb(234, 88, 12)),
        corner_radius: 40.0,
    });

    // 5. True vector VectorGraphic (Circle + SVG Path with arc + Text).
    page1.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(40.0, 340.0, 96.0, 96.0),
        data: Arc::new(VectorGraphicData {
            title: "Chart Icon".to_string(),
            description: None,
            view_box: [0.0, 0.0, 24.0, 24.0],
            primitives: vec![
                VectorPrimitive::Circle {
                    cx: 12.0,
                    cy: 12.0,
                    r: 10.0,
                    fill: Some(VectorColor::fixed(Color::rgb(59, 130, 246))),
                    stroke: Some(VectorColor::current_color()),
                    stroke_width: Some(1.5),
                    stroke_linecap: Some(StrokeLineCap::Round),
                    stroke_linejoin: Some(StrokeLineJoin::Round),
                    label: None,
                },
                VectorPrimitive::Path {
                    d: "M 4 12 A 8 8 0 0 1 20 12 L 12 20 Z".to_string(),
                    fill: Some(VectorColor::fixed(Color::rgb(255, 255, 255))),
                    stroke: None,
                    stroke_width: None,
                    stroke_linecap: None,
                    stroke_linejoin: None,
                    label: None,
                },
                VectorPrimitive::Text {
                    x: 6.0,
                    y: 14.0,
                    content: "矢量".to_string(),
                    fill: Some(VectorColor::fixed(Color::black())),
                    font_size: Some(6.0),
                },
            ],
        }),
        current_color: Color::rgb(15, 23, 42),
    });

    // 6. Image with alpha channel (SMask) on page 2.
    let mut page2 = RenderScene::new();
    let img_id = ImageId::new(99);
    let img_idx = page2.add_draw_call(DrawCall::Image {
        rect: Rect::new(50.0, 50.0, 128.0, 128.0),
        image_id: img_id,
        alt_text: Some("Logo".to_string()),
    });
    page2.set_image_uv(img_idx, [0.0, 0.0, 0.5, 0.5]);

    let mut provider = MemoryImageProvider::new();
    provider.insert(
        img_id,
        PdfImageData::new(
            2,
            2,
            vec![
                255, 0, 0, 255, // opaque red
                0, 255, 0, 128, // semi-transparent green -> triggers /SMask
                0, 0, 255, 255, // opaque blue
                255, 255, 0, 64, // translucent yellow
            ],
        )
        .expect("valid 2x2 RGBA"),
    );

    let doc_flate = PdfRenderer::new()
        .with_image_encoding(PdfImageEncoding::Flate)
        .render_document_with_images(
            &[
                PdfPageSpec::custom(600.0, 800.0, &page1),
                PdfPageSpec::a4_portrait(&page2),
            ],
            &provider,
        )
        .expect("render rich multi-page PDF");

    assert_eq!(doc_flate.page_count, 2);
    assert_exact_xref_offsets(&doc_flate);

    let raw = String::from_utf8_lossy(&doc_flate.bytes);
    // ExtGState opacity table present (/ca /CA) for 0.75 opacity & 0.5 PushLayer.
    assert!(raw.contains("/Type /ExtGState"));
    assert!(raw.contains("/ca 0.750 /CA 1.000"));
    assert!(raw.contains("/ca 0.500 /CA 0.500"));
    // Exact quadratic-to-cubic elevated control points (30.00 760.00 50.00 760.00 70.00 700.00 c) + B.
    assert!(raw.contains("30.00 760.00 50.00 760.00 70.00 700.00 c"));
    assert!(raw.contains("\nB\n"));
    // Dashed border pattern.
    assert!(raw.contains("[4 3] 0 d"));
    // Multi-stop linear shading (FunctionType 3) + radial shading (ShadingType 3).
    assert!(raw.contains("/ShadingType 2"));
    assert!(raw.contains("/FunctionType 3"));
    assert!(raw.contains("/ShadingType 3"));
    assert!(raw.contains("/Sh1 sh"));
    // VectorGraphic true vector round linecap/join + CJK text ("矢量" = 77E2 91CF).
    assert!(raw.contains("1 J 1 j"));
    assert!(raw.contains("<77E291CF> Tj"));
    // Image XObject + SMask + FlateDecode + UV subrect clip + Do.
    assert!(raw.contains("/Type /XObject /Subtype /Image"));
    assert!(raw.contains("/ColorSpace /DeviceRGB"));
    assert!(raw.contains("/ColorSpace /DeviceGray"));
    assert!(raw.contains("/SMask "));
    assert!(raw.contains("/Filter /FlateDecode"));
    assert!(raw.contains("/Im1 Do"));

    // Also verify Raw image mode produces valid exact xref without FlateDecode.
    let doc_raw = PdfRenderer::new()
        .with_image_encoding(PdfImageEncoding::Raw)
        .render_document_with_images(&[PdfPageSpec::a4_portrait(&page2)], &provider)
        .expect("render raw image PDF");
    assert_exact_xref_offsets(&doc_raw);
    assert!(!String::from_utf8_lossy(&doc_raw.bytes).contains("/Filter /FlateDecode"));

    // Verify SystemPrintBridge dry_run accepts the rich PDF.
    let print_bridge = SystemPrintBridge::new().with_dry_run(true);
    let outcome = print_bridge
        .submit_pdf(
            &PrintJobSpec::new("Vector Test")
                .with_copies(1)
                .with_duplex(true)
                .with_media_size(PrintMediaSize::A4),
            &doc_flate,
        )
        .expect("dry-run system print");
    assert!(matches!(outcome, PrintOutcome::Submitted { pages: 2, .. }));
}
