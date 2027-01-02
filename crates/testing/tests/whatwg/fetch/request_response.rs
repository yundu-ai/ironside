//! WHATWG Fetch §2.2.1 Methods, §2.2.3 Statuses, §4.4–§4.5 Redirects,
//! §5.2 Body mixin, and §6 `data:` URL processor WPT spec-gap vectors.

/// WHATWG Fetch §2.2.1 HTTP method normalization, custom methods, forbidden methods,
/// and invalid token character rejection vectors.
#[test]
#[ignore = "spec gap: WHATWG Fetch §2.2.1 method normalization, forbidden methods, and token validation"]
fn fetch_2_2_1_method_normalization_and_validation_vectors() {
    // (input, expected_normalized_or_error, note)
    let cases: &[(&str, Result<&str, &str>, &str)] = &[
        (
            "get",
            Ok("GET"),
            "standard method normalized to ASCII uppercase",
        ),
        ("Post", Ok("POST"), "mixed-case POST normalized"),
        ("put", Ok("PUT"), "lowercase PUT normalized"),
        ("dElEtE", Ok("DELETE"), "mixed-case DELETE normalized"),
        ("head", Ok("HEAD"), "lowercase HEAD normalized"),
        ("oPtIoNs", Ok("OPTIONS"), "mixed-case OPTIONS normalized"),
        (
            "patch",
            Ok("patch"),
            "non-standard/extension method preserves exact case",
        ),
        ("PATCH", Ok("PATCH"), "uppercase PATCH preserved as-is"),
        ("PROPFIND", Ok("PROPFIND"), "WebDAV custom token preserved"),
        ("CONNECT", Err("TypeError"), "forbidden method"),
        (
            "connect",
            Err("TypeError"),
            "forbidden method match is ASCII case-insensitive",
        ),
        ("TRACE", Err("TypeError"), "forbidden method"),
        (
            "Trace",
            Err("TypeError"),
            "forbidden method case-insensitive",
        ),
        ("TRACK", Err("TypeError"), "forbidden method"),
        (
            "tRaCk",
            Err("TypeError"),
            "forbidden method case-insensitive",
        ),
        (
            "",
            Err("TypeError"),
            "empty string is not a valid HTTP token",
        ),
        (
            "GET /",
            Err("TypeError"),
            "space and slash are invalid token characters",
        ),
        ("G\tET", Err("TypeError"), "HTAB is invalid in method token"),
        (
            "GET(1)",
            Err("TypeError"),
            "HTTP delimiters ()<>@,;:\\\"/[]?={} are invalid token chars",
        ),
        (
            "G\u{00E9}T",
            Err("TypeError"),
            "non-ASCII byte invalid in HTTP token",
        ),
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Fetch §2.2.1 method normalization {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Fetch §2.2.3 status classifications (null body, ok, redirect) and
/// §5.5 `Response` constructor status range validation (`200..=599`).
#[test]
#[ignore = "spec gap: WHATWG Fetch §2.2.3 status classifications and Response constructor range validation"]
fn fetch_2_2_3_status_classifications_and_range_vectors() {
    // (status, is_null_body, is_ok, is_redirect, response_ctor_valid)
    let cases: &[(u16, bool, bool, bool, bool)] = &[
        (0, false, false, false, false),
        (100, false, false, false, false),
        (101, true, false, false, false),
        (103, true, false, false, false),
        (199, false, false, false, false),
        (200, false, true, false, true),
        (204, true, true, false, true),
        (205, true, true, false, true),
        (299, false, true, false, true),
        (300, false, false, false, true),
        (301, false, false, true, true),
        (302, false, false, true, true),
        (303, false, false, true, true),
        (304, true, false, false, true),
        (307, false, false, true, true),
        (308, false, false, true, true),
        (599, false, false, false, true),
        (600, false, false, false, false),
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Fetch §2.2.3 status classification {case:?} [{} vectors; <200 or >599 throws RangeError in Response ctor; non-null body with null-body status throws TypeError]",
            cases.len()
        );
    }
}

/// WHATWG Fetch §4.4–§4.5 redirect pipeline (20-redirect cap, `follow`/`error`/`manual`,
/// 303 method rewrite & body drop, cross-origin `Authorization` stripping).
#[test]
#[ignore = "spec gap: WHATWG Fetch §4.4-§4.5 HTTP-redirect fetch rules and 20-redirect cap"]
fn fetch_4_4_redirect_pipeline_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct RedirectCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[RedirectCase] = &[
        RedirectCase {
            name: "20 consecutive redirects succeed; 21st redirect fails with network error",
            section: "§4.4 HTTP-redirect fetch step 9",
            expected: "redirect_count == 20 -> network error before following 21st hop",
        },
        RedirectCase {
            name: "redirect mode 'follow' follows valid Location URL and updates response.redirected",
            section: "§4.4 HTTP-redirect fetch",
            expected: "response.redirected == true, response.url == final URL",
        },
        RedirectCase {
            name: "redirect mode 'error' aborts with network error on 301/302/303/307/308",
            section: "§4.3 HTTP fetch step 6",
            expected: "network error",
        },
        RedirectCase {
            name: "redirect mode 'manual' returns opaqueredirect filtered response",
            section: "§4.3 HTTP fetch / §2.2.6 opaque-redirect filtered response",
            expected: "type == 'opaqueredirect', status == 0, headers empty, body == null",
        },
        RedirectCase {
            name: "303 rewrites non-GET/HEAD method to GET, drops body, strips request-body-header names",
            section: "§4.4 HTTP-redirect fetch step 13",
            expected: "method == GET, body == null, Content-Type/Encoding/Language/Location removed",
        },
        RedirectCase {
            name: "301/302 rewrite POST to GET and drop body; 307/308 preserve method and body",
            section: "§4.4 HTTP-redirect fetch step 13",
            expected: "301/302 POST -> GET; 307/308 POST -> POST with original body",
        },
        RedirectCase {
            name: "cross-origin redirect strips Authorization header; same-origin preserves it",
            section: "§4.4 HTTP-redirect fetch step 15",
            expected: "Authorization removed when next URL origin != current URL origin",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Fetch §4.4-§4.5 redirect pipeline {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Fetch §5.2 Body mixin (`bodyUsed` disturbed/locked state, `clone()` teeing,
/// and `arrayBuffer`/`text`/`json`/`bytes`/`formData` consumption methods).
#[test]
#[ignore = "spec gap: WHATWG Fetch §5.2 Body mixin disturbed/locked state, clone teeing, and consumers"]
fn fetch_5_2_body_mixin_and_clone_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct BodyCase {
        name: &'static str,
        section: &'static str,
        expected: &'static str,
    }

    let cases: &[BodyCase] = &[
        BodyCase {
            name: "bodyUsed is false initially, true after consumption or getReader()",
            section: "§5.2 Body.bodyUsed",
            expected: "bodyUsed == true when stream is disturbed or locked",
        },
        BodyCase {
            name: "second body consumption on disturbed/locked body rejects with TypeError",
            section: "§5.2 consume body",
            expected: "rejected promise with TypeError",
        },
        BodyCase {
            name: "clone() tees underlying ReadableStream into two independent readable bodies",
            section: "§5.4 Request.clone / §5.5 Response.clone",
            expected: "original and clone both resolve identical bytes independently",
        },
        BodyCase {
            name: "clone() on disturbed or locked Request/Response throws TypeError synchronously",
            section: "§5.4 Request.clone / §5.5 Response.clone",
            expected: "throws TypeError",
        },
        BodyCase {
            name: "text() decodes UTF-8 and strips leading UTF-8 BOM (EF BB BF)",
            section: "§5.2 Body.text",
            expected: "BOM stripped; invalid UTF-8 sequences replaced with U+FFFD",
        },
        BodyCase {
            name: "arrayBuffer() and bytes() return exact raw bytes including any BOM",
            section: "§5.2 Body.arrayBuffer / Body.bytes",
            expected: "ArrayBuffer / Uint8Array preserving raw bytes",
        },
        BodyCase {
            name: "json() parses UTF-8 JSON; malformed JSON rejects with SyntaxError",
            section: "§5.2 Body.json",
            expected: "parsed JS value or SyntaxError rejection",
        },
        BodyCase {
            name: "formData() parses multipart/form-data and application/x-www-form-urlencoded",
            section: "§5.2 Body.formData",
            expected: "FormData entries; unsupported/missing MIME rejects with TypeError",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Fetch §5.2 Body mixin {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Fetch §6 `data:` URL processor (base64 flag, default `text/plain;charset=US-ASCII`,
/// percent-decoding, fragment stripping, and error cases).
#[test]
#[ignore = "spec gap: WHATWG Fetch §6 data: URL processor (base64, default MIME, percent-decoding)"]
fn fetch_6_data_url_processor_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct DataUrlCase {
        url: &'static str,
        expected_mime: Option<&'static str>,
        expected_body: Option<&'static [u8]>,
        note: &'static str,
    }

    let cases: &[DataUrlCase] = &[
        DataUrlCase {
            url: "data:,Hello%2C%20World!",
            expected_mime: Some("text/plain;charset=US-ASCII"),
            expected_body: Some(b"Hello, World!"),
            note: "empty mediatype defaults to text/plain;charset=US-ASCII with percent-decoding",
        },
        DataUrlCase {
            url: "data:;charset=utf-8,hi%20there",
            expected_mime: Some("text/plain;charset=utf-8"),
            expected_body: Some(b"hi there"),
            note: "leading semicolon prepends text/plain",
        },
        DataUrlCase {
            url: "data:text/plain;base64,SGVsbG8sIFdvcmxkIQ==",
            expected_mime: Some("text/plain"),
            expected_body: Some(b"Hello, World!"),
            note: "base64 flag triggers forgiving-base64 decode",
        },
        DataUrlCase {
            url: "data:application/octet-stream;BASE64,AQ ID",
            expected_mime: Some("application/octet-stream"),
            expected_body: Some(&[0x01, 0x02, 0x03]),
            note: "ASCII case-insensitive ;base64 and forgiving whitespace removal",
        },
        DataUrlCase {
            url: "data:text/plain,abc#frag",
            expected_mime: Some("text/plain"),
            expected_body: Some(b"abc"),
            note: "URL fragment is excluded before data: URL processing",
        },
        DataUrlCase {
            url: "data:text/plain;base64,!!!invalid!!!",
            expected_mime: None,
            expected_body: None,
            note: "invalid base64 payload returns failure (network error)",
        },
        DataUrlCase {
            url: "data:text/plain-missing-comma",
            expected_mime: None,
            expected_body: None,
            note: "missing ',' separator returns failure (network error)",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Fetch §6 data: URL processor {case:?} [{} vectors]",
            cases.len()
        );
    }
}
