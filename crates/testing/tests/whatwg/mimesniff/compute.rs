//! WHATWG MIME Sniffing §7 (`#rules-for-identifying-an-unknown-mime-type`,
//! `#rules-for-determining-the-computed-mime-type-of-a-resource`, `nosniff`)
//! & §8 (`#context-specific-sniffing`) WPT-grade conformance test vectors.

/// WHATWG MIME Sniffing §7.1 `#rules-for-identifying-an-unknown-mime-type`:
/// HTML tag sniffing, XML/PDF/PostScript, UTF-16BE/LE & UTF-8 BOMs, and text/binary fallback.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §7.1 — identify_unknown_mime_type HTML/XML/PDF/PS/BOM rules not yet implemented"]
fn mimesniff_7_1_unknown_mime_html_tag_and_prolog_vectors() {
    #[derive(Debug)]
    struct UnknownSniffCase {
        label: &'static str,
        sniff_scriptable: bool,
        body: &'static [u8],
        expected: &'static str,
    }

    const fn uc(
        label: &'static str,
        sniff_scriptable: bool,
        body: &'static [u8],
        expected: &'static str,
    ) -> UnknownSniffCase {
        UnknownSniffCase {
            label,
            sniff_scriptable,
            body,
            expected,
        }
    }

    let cases: &[UnknownSniffCase] = &[
        // HTML tag sniffing (sniff-scriptable=true, case-insensitive + SP or '>')
        uc(
            "DOCTYPE+ws",
            true,
            b" \t\n\r\x0C<!DOCTYPE HTML>",
            "text/html",
        ),
        uc(
            "doctype+SP",
            true,
            b"<!doctype html PUBLIC \"x\">",
            "text/html",
        ),
        uc("<HTML>", true, b"<HTML><body>hi</body></html>", "text/html"),
        uc("<html +SP", true, b"<html lang=\"en\">", "text/html"),
        uc(
            "<HEAD>",
            true,
            b"\n<head><title>t</title></head>",
            "text/html",
        ),
        uc(
            "<SCRIPT>",
            true,
            b"<script src=\"a.js\"></script>",
            "text/html",
        ),
        uc(
            "<IFRAME>",
            true,
            b"<iframe src=\"x\"></iframe>",
            "text/html",
        ),
        uc("<H1>", true, b"<h1>heading</h1>", "text/html"),
        uc("<!-- +SP", true, b"<!-- comment -->", "text/html"),
        uc("<!-->", true, b"<!-->", "text/html"),
        uc("<HTMLX> no term", true, b"<HTMLX>", "text/plain"),
        uc("<script\\t> no term", true, b"<script\t>", "text/plain"),
        uc(
            "scriptable=false HTML",
            false,
            b"<!DOCTYPE HTML><html/>",
            "text/plain",
        ),
        // XML, PDF, PostScript
        uc(
            "<?xml prolog",
            true,
            b"  <?xml version=\"1.0\"?><r/>",
            "text/xml",
        ),
        uc(
            "<?XML wrong case",
            true,
            b"<?XML version=\"1.0\"?>",
            "text/plain",
        ),
        uc(
            "scriptable=false XML",
            false,
            b"<?xml version=\"1.0\"?>",
            "text/plain",
        ),
        uc("%PDF- scriptable", true, b"%PDF-1.7\n", "application/pdf"),
        uc("%PDF- non-scriptable", false, b"%PDF-1.7\n", "text/plain"),
        uc(
            "%!PS-Adobe-",
            false,
            b"%!PS-Adobe-3.0\n",
            "application/postscript",
        ),
        // BOM rules (matched BEFORE binary-data-byte check -> always text/plain)
        uc(
            "UTF-16BE BOM",
            false,
            &[0xFE, 0xFF, 0x00, 0x41],
            "text/plain",
        ),
        uc(
            "UTF-16LE BOM",
            false,
            &[0xFF, 0xFE, 0x41, 0x00],
            "text/plain",
        ),
        uc(
            "UTF-8 BOM+NUL",
            false,
            &[0xEF, 0xBB, 0xBF, 0x00, 0x01],
            "text/plain",
        ),
        // Fallback: image/media -> text/plain -> application/octet-stream
        uc(
            "PNG non-scriptable",
            false,
            b"\x89PNG\r\n\x1A\nrest",
            "image/png",
        ),
        uc(
            "UTF-8 plain text",
            true,
            "hello 世界\r\n\t".as_bytes(),
            "text/plain",
        ),
        uc(
            "binary fallback",
            true,
            &[0x00, 0x01, 0x02, 0x03],
            "application/octet-stream",
        ),
    ];

    if let Some(case) = cases.first() {
        let _ = (case.label, case.sniff_scriptable, case.body, case.expected);
        unimplemented!(
            "WHATWG §7.1 identify_unknown_mime_type: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §7.2–§7.3 computed MIME type, `X-Content-Type-Options: nosniff`,
/// and §7.2.1 Apache bug text/binary disambiguation vectors.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §7.2/§7.3 — compute_mime_type, nosniff & Apache-bug rules not yet implemented"]
fn mimesniff_7_2_computed_mime_and_nosniff_vectors() {
    #[derive(Debug)]
    struct ComputeMimeCase {
        label: &'static str,
        supplied: Option<&'static str>,
        no_sniff: bool,
        body: &'static [u8],
        expected: &'static str,
    }

    const fn cc(
        label: &'static str,
        supplied: Option<&'static str>,
        no_sniff: bool,
        body: &'static [u8],
        expected: &'static str,
    ) -> ComputeMimeCase {
        ComputeMimeCase {
            label,
            supplied,
            no_sniff,
            body,
            expected,
        }
    }

    let png = b"\x89PNG\r\n\x1A\nrest";
    let html = b"<!DOCTYPE HTML><html></html>";
    let bin = &[0x00, 0x01, 0x02, 0x03];
    let bom_le = &[0xFF, 0xFE, 0x41, 0x00];

    let cases: &[ComputeMimeCase] = &[
        cc("no CT -> HTML", None, false, html, "text/html"),
        cc("no CT + nosniff", None, true, html, "text/plain"),
        cc(
            "unknown/unknown",
            Some("unknown/unknown"),
            false,
            b"%PDF-1.7\n",
            "application/pdf",
        ),
        cc(
            "app/unknown",
            Some("application/unknown"),
            false,
            png,
            "image/png",
        ),
        cc("*/*", Some("*/*"), false, png, "image/png"),
        cc(
            "nosniff text/plain",
            Some("text/plain"),
            true,
            png,
            "text/plain",
        ),
        cc(
            "nosniff octet",
            Some("application/octet-stream"),
            true,
            html,
            "application/octet-stream",
        ),
        cc(
            "Apache text/plain",
            Some("text/plain"),
            false,
            bin,
            "application/octet-stream",
        ),
        cc(
            "Apache ISO-8859-1",
            Some("text/plain; charset=ISO-8859-1"),
            false,
            bin,
            "application/octet-stream",
        ),
        cc(
            "Apache UTF-8+BOM",
            Some("text/plain; charset=UTF-8"),
            false,
            bom_le,
            "text/plain",
        ),
        cc(
            "lowercase utf-8 skip",
            Some("text/plain; charset=utf-8"),
            false,
            bin,
            "text/plain;charset=utf-8",
        ),
        cc(
            "XML +xml no sniff",
            Some("application/xhtml+xml"),
            false,
            png,
            "application/xhtml+xml",
        ),
        cc(
            "image sniff PNG",
            Some("image/jpeg"),
            false,
            png,
            "image/png",
        ),
        cc("image nosniff", Some("image/jpeg"), true, png, "image/jpeg"),
    ];

    if let Some(case) = cases.first() {
        let _ = (
            case.label,
            case.supplied,
            case.no_sniff,
            case.body,
            case.expected,
        );
        unimplemented!(
            "WHATWG §7.2/§7.3 compute_mime_type: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §8 `#context-specific-sniffing`: image (§8.2), audio-or-video (§8.3),
/// font (§8.5), script (§8.7), and style (§8.8) context branches.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §8 — context-specific sniffing (image/audio-video/font/script/style) not yet implemented"]
fn mimesniff_8_context_specific_sniffing_vectors() {
    #[derive(Debug)]
    struct ContextSniffCase {
        label: &'static str,
        context: &'static str,
        supplied: Option<&'static str>,
        body: &'static [u8],
        expected: &'static str,
    }

    const fn xc(
        label: &'static str,
        context: &'static str,
        supplied: Option<&'static str>,
        body: &'static [u8],
        expected: &'static str,
    ) -> ContextSniffCase {
        ContextSniffCase {
            label,
            context,
            supplied,
            body,
            expected,
        }
    }

    let png = b"\x89PNG\r\n\x1A\nrest";
    let mp4 = b"\x00\x00\x00\x10ftypmp41\x00\x00\x00\x00";
    let woff2 = b"wOF2\x00\x01\x00\x00";

    let cases: &[ContextSniffCase] = &[
        // §8.2 Sniffing in an image context
        xc(
            "img XML bypass",
            "image",
            Some("image/svg+xml"),
            png,
            "image/svg+xml",
        ),
        xc(
            "img PNG sniff",
            "image",
            Some("application/octet-stream"),
            png,
            "image/png",
        ),
        xc(
            "img fallback",
            "image",
            Some("text/plain"),
            b"not an image",
            "text/plain",
        ),
        // §8.3 Sniffing in an audio or video context
        xc(
            "av XML bypass",
            "audio-or-video",
            Some("application/xml"),
            b"OggS\x00\x02",
            "application/xml",
        ),
        xc(
            "av MP4 sniff",
            "audio-or-video",
            Some("application/octet-stream"),
            mp4,
            "video/mp4",
        ),
        xc(
            "av fallback",
            "audio-or-video",
            Some("application/octet-stream"),
            b"plain",
            "application/octet-stream",
        ),
        // §8.5 Sniffing in a font context
        xc(
            "font XML bypass",
            "font",
            Some("image/svg+xml"),
            woff2,
            "image/svg+xml",
        ),
        xc(
            "font WOFF2",
            "font",
            Some("application/octet-stream"),
            woff2,
            "font/woff2",
        ),
        xc(
            "font OTF",
            "font",
            None,
            b"OTTO\x00\x0C\x00\x80",
            "font/otf",
        ),
        xc(
            "font fallback",
            "font",
            Some("application/octet-stream"),
            b"not font",
            "application/octet-stream",
        ),
        // §8.7 Sniffing in a script context (never sniffs body)
        xc(
            "script JS kept",
            "script",
            Some("text/javascript"),
            png,
            "text/javascript",
        ),
        xc(
            "script non-JS",
            "script",
            Some("text/plain"),
            b"console.log(1);",
            "text/plain",
        ),
        // §8.8 Sniffing in a style context (never sniffs body)
        xc(
            "style CSS kept",
            "style",
            Some("text/css"),
            b"<!DOCTYPE HTML>",
            "text/css",
        ),
        xc(
            "style non-CSS",
            "style",
            Some("text/plain"),
            b"body { color: red; }",
            "text/plain",
        ),
    ];

    if let Some(case) = cases.first() {
        let _ = (
            case.label,
            case.context,
            case.supplied,
            case.body,
            case.expected,
        );
        unimplemented!(
            "WHATWG §8 context-specific sniffing: {case:?} [{} vectors]",
            cases.len()
        );
    }
}
