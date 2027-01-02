use std::path::Path;

use ironside_core::component::DragPayload;
use ironside_core::os_capabilities::{
    ClipboardFormat, ClipboardImagePayload, ClipboardPayload, PickedItem,
};
use ironside_engine::bitmap::{
    BitmapDecodeOptions, BitmapError, BitmapSyncState, BitmapTextureRegistry, DecodedBitmap,
};
use ironside_engine::vector::{SvgParseError, SvgParseOptions, parse_svg, svg_to_vector_graphic};
use ironside_platform::os_capabilities::share_picker::{infer_mime_type, sniff_mime_type};

/// Active: real Ironside SVG parser rejects non-SVG roots, DTDs, scripts, and binary spoofs.
#[test]
fn mimesniff_active_real_svg_parser_content_validation() {
    let valid_svg = r#"<svg viewBox="0 0 24 24"><rect x="0" y="0" width="24" height="24"/></svg>"#;
    let parsed = svg_to_vector_graphic(valid_svg).expect("valid SVG MUST parse");
    assert_eq!(parsed.graphic.view_box, [0.0, 0.0, 24.0, 24.0]);
    assert_eq!(parsed.graphic.primitives.len(), 1);

    // HTML/XML spoof with non-`<svg>` root MUST be rejected as InvalidRoot.
    let html_spoof = "<html><body>not an svg</body></html>";
    assert!(matches!(
        svg_to_vector_graphic(html_spoof),
        Err(SvgParseError::InvalidRoot { found }) if found == "html"
    ));

    // XML DTD / entity expansion MUST be unconditionally rejected.
    let dtd_svg = r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://example.com"><svg viewBox="0 0 1 1"/>"#;
    assert!(matches!(
        svg_to_vector_graphic(dtd_svg),
        Err(SvgParseError::ForbiddenElement { element, .. }) if element == "DOCTYPE"
    ));

    // Active `<script>` inside SVG MUST be rejected.
    let script_svg = r#"<svg viewBox="0 0 10 10"><script>alert(1)</script></svg>"#;
    assert!(matches!(
        svg_to_vector_graphic(script_svg),
        Err(SvgParseError::ForbiddenElement { element, .. }) if element == "script"
    ));

    // Binary/plain-text spoof masquerading as SVG fails XML parsing.
    assert!(matches!(
        svg_to_vector_graphic("\u{0089}PNG\r\n\u{001A}\n"),
        Err(SvgParseError::XmlError { .. })
    ));

    // Size limit enforcement.
    let tiny_opts = SvgParseOptions {
        max_bytes: 16,
        ..SvgParseOptions::default()
    };
    assert!(matches!(
        parse_svg(valid_svg, &tiny_opts),
        Err(SvgParseError::LimitExceeded {
            kind: "max_bytes",
            limit: 16
        })
    ));
}

/// Active: real Ironside `DecodedBitmap` & `BitmapTextureRegistry` enforce pixel-buffer invariants.
#[test]
fn mimesniff_active_real_bitmap_validation_and_registry() {
    assert!(matches!(
        DecodedBitmap::from_rgba(0, 4, vec![]),
        Err(BitmapError::InvalidDimensions {
            width: 0,
            height: 4
        })
    ));
    assert!(matches!(
        DecodedBitmap::from_rgba(2, 2, vec![0; 12]),
        Err(BitmapError::InvalidRgbaLength {
            expected: 16,
            actual: 12
        })
    ));

    let bmp = DecodedBitmap::from_rgba(2, 2, vec![255; 16]).expect("valid 2x2 RGBA8");
    assert_eq!((bmp.width(), bmp.height()), (2, 2));
    assert_eq!(BitmapDecodeOptions::default().max_dimension, 8192);

    let registry = BitmapTextureRegistry::new();
    let id = registry.insert(bmp.clone());
    let mut sync = BitmapSyncState::new();
    let delta = registry.sync_delta(&mut sync, false);
    assert_eq!(delta.uploads.len(), 1);
    assert_eq!(delta.uploads[0].0, id);
    assert!(registry.remove(id));
    let removal = registry.sync_delta(&mut sync, false);
    assert_eq!(removal.removals, vec![id]);
}

/// Active: real Ironside `DragPayload`, `PickedItem`, and `ClipboardPayload` MIME/format carriers.
#[test]
fn mimesniff_active_real_core_mime_and_clipboard_carriers() {
    let drag = DragPayload::text("hello");
    assert_eq!(drag.mime, "text/plain");
    assert_eq!(drag.data, "hello");

    let item = PickedItem {
        path_or_uri: "/tmp/diagram.png".into(),
        display_name: Some("diagram.png".into()),
        mime_type: Some("image/png".into()),
        size_bytes: Some(1024),
    };
    assert_eq!(item.mime_type.as_deref(), Some("image/png"));

    let valid_img = ClipboardImagePayload {
        width: 1,
        height: 2,
        rgba: vec![0; 8],
    };
    assert!(valid_img.is_valid());
    let invalid_img = ClipboardImagePayload {
        width: 1,
        height: 2,
        rgba: vec![0; 7],
    };
    assert!(!invalid_img.is_valid());

    let cases = [
        (
            ClipboardPayload::Text { text: "a".into() },
            ClipboardFormat::Text,
        ),
        (
            ClipboardPayload::Html {
                html: "<p>a</p>".into(),
                alt_text: Some("a".into()),
            },
            ClipboardFormat::Html,
        ),
        (
            ClipboardPayload::Image(valid_img),
            ClipboardFormat::ImageRgba,
        ),
        (
            ClipboardPayload::Files {
                paths: vec!["/a".into()],
            },
            ClipboardFormat::Files,
        ),
    ];
    for (payload, expected_fmt) in cases {
        assert_eq!(payload.format(), expected_fmt);
    }
}

/// Active: real `ironside_platform::os_capabilities::share_picker::{sniff_mime_type, infer_mime_type}`
/// implements WHATWG MIME Sniffing §6 magic-byte detection and extension fallback.
#[test]
fn mimesniff_active_platform_sniff_mime_type_and_infer_extension() {
    let magic_cases: &[(&str, &[u8], Option<&str>)] = &[
        ("empty input", b"", None),
        (
            "PNG 8-byte signature",
            b"\x89PNG\r\n\x1A\n\x00",
            Some("image/png"),
        ),
        ("truncated PNG header", b"\x89PNG\r\n", None),
        (
            "JPEG SOI+marker",
            &[0xFF, 0xD8, 0xFF, 0xE0],
            Some("image/jpeg"),
        ),
        ("GIF87a", b"GIF87a\x01\x00", Some("image/gif")),
        ("GIF89a", b"GIF89a\x01\x00", Some("image/gif")),
        (
            "WebP RIFF+WEBPVP",
            b"RIFF\x12\x34\x56\x78WEBPVP8 ",
            Some("image/webp"),
        ),
        ("BMP signature", b"BM\x00\x00\x00\x00", Some("image/bmp")),
        (
            "ICO signature",
            &[0x00, 0x00, 0x01, 0x00, 0x01, 0x00],
            Some("image/x-icon"),
        ),
        (
            "CUR signature",
            &[0x00, 0x00, 0x02, 0x00, 0x01, 0x00],
            Some("image/x-icon"),
        ),
        ("PDF signature", b"%PDF-1.7\n", Some("application/pdf")),
        (
            "ZIP signature",
            b"PK\x03\x04\x14\x00",
            Some("application/zip"),
        ),
        (
            "GZIP signature",
            &[0x1F, 0x8B, 0x08, 0x00],
            Some("application/gzip"),
        ),
        (
            "WASM signature",
            b"\x00asm\x01\x00\x00\x00",
            Some("application/wasm"),
        ),
        ("OggS signature", b"OggS\x00\x02", Some("application/ogg")),
        ("MP3 ID3 tag", b"ID3\x03\x00\x00", Some("audio/mpeg")),
        (
            "MP3 MPEG1 Layer3 sync",
            &[0xFF, 0xFB, 0x90, 0x00],
            Some("audio/mpeg"),
        ),
        (
            "MP3 reserved layer rejected",
            &[0xFF, 0xE0, 0x90, 0x00],
            None,
        ),
        (
            "WAV RIFF+WAVE",
            b"RIFF\x24\x00\x00\x00WAVEfmt ",
            Some("audio/wav"),
        ),
        (
            "MP4 ftyp box",
            b"\x00\x00\x00\x18ftypisom",
            Some("video/mp4"),
        ),
        (
            "WebM EBML",
            &[0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x82],
            Some("video/webm"),
        ),
        (
            "Matroska EBML",
            b"\x1A\x45\xDF\xA3\x00matroska",
            Some("video/x-matroska"),
        ),
        (
            "SVG direct",
            b"<svg viewBox=\"0 0 1 1\"/>",
            Some("image/svg+xml"),
        ),
        (
            "SVG with UTF-8 BOM + whitespace",
            b"\xEF\xBB\xBF \n\t<SVG>",
            Some("image/svg+xml"),
        ),
        (
            "SVG after XML prolog",
            b"<?xml version=\"1.0\"?>\n<svg/>",
            Some("image/svg+xml"),
        ),
        ("non-SVG tag prefix rejected", b"<svgx/>", None),
        ("plain text returns None", b"hello world", None),
    ];

    for &(label, bytes, expected) in magic_cases {
        assert_eq!(sniff_mime_type(bytes), expected, "case: {label}");
    }

    let ext_cases: &[(&str, Option<&str>)] = &[
        ("photo.PNG", Some("image/png")),
        ("pic.jpg", Some("image/jpeg")),
        ("pic.JPEG", Some("image/jpeg")),
        ("anim.webp", Some("image/webp")),
        ("icon.svg", Some("image/svg+xml")),
        ("clip.mp4", Some("video/mp4")),
        ("movie.mkv", Some("video/x-matroska")),
        ("clip.webm", Some("video/webm")),
        ("song.mp3", Some("audio/mpeg")),
        ("doc.pdf", Some("application/pdf")),
        ("data.json", Some("application/json")),
        ("notes.md", Some("text/markdown")),
        ("archive.zip", Some("application/zip")),
        ("no_extension", None),
        ("font.woff2", None),
    ];

    for &(path, expected) in ext_cases {
        assert_eq!(
            infer_mime_type(Path::new(path)).as_deref(),
            expected,
            "path: {path}"
        );
    }
}
