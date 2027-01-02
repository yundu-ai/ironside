use ironside_core::os_capabilities::{
    ClipboardFormat, ClipboardImagePayload, ClipboardPayload, OsCapabilityError,
};

use super::windows::{
    decode_hdrop_paths, decode_rgba_from_dib, decode_windows_cf_html, encode_dib_from_rgba,
    encode_hdrop_paths, encode_windows_cf_html,
};
use super::{clipboard_read, clipboard_write, validate_clipboard_payload};

#[test]
fn clipboard_validation_rejects_malformed_images_and_file_lists() {
    assert_eq!(
        clipboard_write(&ClipboardPayload::Image(ClipboardImagePayload {
            width: 2,
            height: 2,
            rgba: vec![0; 4], // expected 16
        })),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        validate_clipboard_payload(&ClipboardPayload::Files { paths: vec![] }),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        validate_clipboard_payload(&ClipboardPayload::Files {
            paths: vec!["/tmp/bad\0path".to_string()],
        }),
        Err(OsCapabilityError::InvalidInput)
    );
    assert!(validate_clipboard_payload(&ClipboardPayload::Text { text: "ok".into() }).is_ok());
}

#[test]
fn windows_multimodal_clipboard_wire_codecs_roundtrip_cleanly() {
    // CF_HTML
    let html = "<b>Hello Ironside</b>";
    let encoded_html = encode_windows_cf_html(html);
    assert_eq!(decode_windows_cf_html(&encoded_html).as_deref(), Some(html));

    // CF_DIB 32bpp RGBA <-> bottom-up BGRA
    let img = ClipboardImagePayload {
        width: 2,
        height: 2,
        rgba: vec![
            255, 0, 0, 255, // top-left red
            0, 255, 0, 255, // top-right green
            0, 0, 255, 128, // bottom-left blue half-alpha
            10, 20, 30, 255, // bottom-right dark
        ],
    };
    let dib = encode_dib_from_rgba(&img).expect("encode CF_DIB");
    assert_eq!(decode_rgba_from_dib(&dib), Some(img));

    // CF_HDROP
    let files = vec![
        "C:\\Users\\alice\\report.pdf".to_string(),
        "C:\\Users\\alice\\diagram.png".to_string(),
    ];
    let hdrop = encode_hdrop_paths(&files);
    assert_eq!(decode_hdrop_paths(&hdrop), files);
}

#[test]
fn live_clipboard_read_never_panics_on_host() {
    // Read-only probe verifies non-destructive multimodal read or structured error when headless.
    for fmt in [
        ClipboardFormat::Text,
        ClipboardFormat::Html,
        ClipboardFormat::ImageRgba,
        ClipboardFormat::Files,
    ] {
        match clipboard_read(fmt) {
            Ok(_) | Err(OsCapabilityError::Unavailable | OsCapabilityError::Unsupported) => {}
            Err(other) => panic!("unexpected clipboard error for {fmt:?}: {other:?}"),
        }
    }
}
