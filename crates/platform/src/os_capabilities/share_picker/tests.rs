use std::path::{Path, PathBuf};

use ironside_core::os_capabilities::{
    FileFilterSpec, FilePickerRequest, MediaKind, OsCapabilityError, SaveFileRequest, ShareRequest,
};

use super::linux::build_linux_share_uri;
use super::{
    build_pick_files_dialog_request, build_save_file_dialog_request, infer_mime_type,
    media_filter_spec, path_to_picked_item, pick_files, save_file, share, sniff_mime_type,
};

#[test]
fn share_and_picker_validation_mime_and_linux_uri_formatting_work() {
    assert_eq!(
        share(&ShareRequest::default()),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        share(&ShareRequest {
            url: Some("javascript:alert(1)".into()),
            ..Default::default()
        }),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        share(&ShareRequest {
            file_paths: vec!["/tmp/bad\0file".into()],
            ..Default::default()
        }),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        pick_files(&FilePickerRequest {
            default_directory: Some("   ".into()),
            ..Default::default()
        }),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        save_file(&SaveFileRequest {
            suggested_name: Some("out\0.txt".into()),
            ..Default::default()
        }),
        Err(OsCapabilityError::InvalidInput)
    );

    assert!(
        media_filter_spec(MediaKind::Image)
            .extensions
            .contains(&"png".to_string())
    );
    assert!(
        media_filter_spec(MediaKind::Video)
            .extensions
            .contains(&"mp4".to_string())
    );
    assert_eq!(
        infer_mime_type(Path::new("/tmp/photo.PNG")).as_deref(),
        Some("image/png")
    );
    assert_eq!(
        infer_mime_type(Path::new("/tmp/report.pdf")).as_deref(),
        Some("application/pdf")
    );
    assert_eq!(infer_mime_type(Path::new("/tmp/archive.unknown")), None);

    let item = path_to_picked_item(Path::new("/tmp/demo.json"));
    assert_eq!(item.display_name.as_deref(), Some("demo.json"));
    assert_eq!(item.mime_type.as_deref(), Some("application/json"));

    assert_eq!(
        build_linux_share_uri(&ShareRequest {
            url: Some("https://ironside.dev".into()),
            ..Default::default()
        })
        .as_deref(),
        Some("https://ironside.dev")
    );
    assert_eq!(
        build_linux_share_uri(&ShareRequest {
            file_paths: vec!["/tmp/my report.pdf".into()],
            ..Default::default()
        })
        .as_deref(),
        Some("file:///tmp/my%20report.pdf")
    );
    let mailto = build_linux_share_uri(&ShareRequest {
        title: Some("Release Notes".into()),
        text: Some("Hello world".into()),
        ..Default::default()
    })
    .expect("text share mailto uri");
    assert!(mailto.starts_with("mailto:?subject=Release%20Notes&body=Hello%20world"));
}

#[test]
fn default_directory_is_forwarded_into_file_dialog_request_for_pick_and_save() {
    let pick_req = FilePickerRequest {
        title: Some("Open Project".into()),
        multiple: true,
        directory: false,
        filters: vec![FileFilterSpec {
            label: "Images".into(),
            extensions: vec!["png".into()],
        }],
        default_directory: Some("/tmp/ironside-open".into()),
    };
    let pick_dlg = build_pick_files_dialog_request(&pick_req);
    assert_eq!(pick_dlg.title.as_deref(), Some("Open Project"));
    assert_eq!(pick_dlg.default_file_name, None);
    assert_eq!(
        pick_dlg.default_directory,
        Some(PathBuf::from("/tmp/ironside-open"))
    );
    assert_eq!(pick_dlg.filters.len(), 1);

    let pick_no_dir = build_pick_files_dialog_request(&FilePickerRequest::default());
    assert_eq!(pick_no_dir.default_directory, None);

    let save_req = SaveFileRequest {
        title: Some("Export Report".into()),
        suggested_name: Some("report.pdf".into()),
        filters: vec![FileFilterSpec {
            label: "PDF".into(),
            extensions: vec!["pdf".into()],
        }],
        default_directory: Some("/tmp/ironside-save".into()),
    };
    let save_dlg = build_save_file_dialog_request(&save_req);
    assert_eq!(save_dlg.title.as_deref(), Some("Export Report"));
    assert_eq!(save_dlg.default_file_name.as_deref(), Some("report.pdf"));
    assert_eq!(
        save_dlg.default_directory,
        Some(PathBuf::from("/tmp/ironside-save"))
    );
    assert_eq!(save_dlg.filters.len(), 1);
}

#[test]
fn sniff_mime_type_detects_whatwg_magic_byte_signatures() {
    // Images
    assert_eq!(
        sniff_mime_type(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"),
        Some("image/png")
    );
    assert_eq!(
        sniff_mime_type(&[0xFF, 0xD8, 0xFF, 0xE0]),
        Some("image/jpeg")
    );
    assert_eq!(sniff_mime_type(b"GIF87a\x01\x00"), Some("image/gif"));
    assert_eq!(sniff_mime_type(b"GIF89a\x01\x00"), Some("image/gif"));
    assert_eq!(
        sniff_mime_type(b"RIFF\x24\x00\x00\x00WEBPVP8 "),
        Some("image/webp")
    );
    assert_eq!(sniff_mime_type(b"BM\x36\x00\x00\x00"), Some("image/bmp"));
    assert_eq!(
        sniff_mime_type(&[0x00, 0x00, 0x01, 0x00, 0x01, 0x00]),
        Some("image/x-icon")
    );
    assert_eq!(
        sniff_mime_type(&[0x00, 0x00, 0x02, 0x00, 0x01, 0x00]),
        Some("image/x-icon")
    );
    assert_eq!(
        sniff_mime_type(b"\xEF\xBB\xBF  \n\t<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
        Some("image/svg+xml")
    );
    assert_eq!(
        sniff_mime_type(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg viewBox=\"0 0 10 10\"/>"
        ),
        Some("image/svg+xml")
    );
    assert_eq!(
        sniff_mime_type(b"<?xml version=\"1.0\"?><note>not svg</note>"),
        None
    );

    // Archives / Docs / Audio / Video / WASM
    assert_eq!(sniff_mime_type(b"%PDF-1.7\n"), Some("application/pdf"));
    assert_eq!(
        sniff_mime_type(&[0x50, 0x4B, 0x03, 0x04, 0x14, 0x00]),
        Some("application/zip")
    );
    assert_eq!(
        sniff_mime_type(&[0x1F, 0x8B, 0x08, 0x00]),
        Some("application/gzip")
    );
    assert_eq!(sniff_mime_type(b"OggS\x00\x02"), Some("application/ogg"));
    assert_eq!(sniff_mime_type(b"ID3\x03\x00"), Some("audio/mpeg"));
    assert_eq!(
        sniff_mime_type(&[0xFF, 0xFB, 0x90, 0x00]),
        Some("audio/mpeg")
    );
    assert_eq!(
        sniff_mime_type(b"RIFF\x24\x00\x00\x00WAVEfmt "),
        Some("audio/wav")
    );
    assert_eq!(
        sniff_mime_type(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00"),
        Some("video/mp4")
    );
    assert_eq!(
        sniff_mime_type(b"\x1A\x45\xDF\xA3\x9F\x42\x82\x84webm"),
        Some("video/webm")
    );
    assert_eq!(
        sniff_mime_type(b"\x1A\x45\xDF\xA3\x9F\x42\x82\x88matroska"),
        Some("video/x-matroska")
    );
    assert_eq!(
        sniff_mime_type(b"\x00asm\x01\x00\x00\x00"),
        Some("application/wasm")
    );

    assert_eq!(sniff_mime_type(b""), None);
    assert_eq!(sniff_mime_type(b"plain text content"), None);
}

#[test]
fn path_to_picked_item_prefers_magic_byte_sniffing_over_extension() {
    let dir = std::env::temp_dir().join(format!("ironside-mime-sniff-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp test dir");

    let png_bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01";

    // Spoofed .txt extension containing real PNG magic bytes.
    let spoofed_path = dir.join("spoofed.txt");
    std::fs::write(&spoofed_path, png_bytes).expect("write spoofed png");
    let spoofed_item = path_to_picked_item(&spoofed_path);
    assert_eq!(spoofed_item.mime_type.as_deref(), Some("image/png"));
    assert_eq!(spoofed_item.size_bytes, Some(png_bytes.len() as u64));

    // Extensionless file containing real PNG magic bytes.
    let extensionless_path = dir.join("avatar_blob");
    std::fs::write(&extensionless_path, png_bytes).expect("write extensionless png");
    let extensionless_item = path_to_picked_item(&extensionless_path);
    assert_eq!(extensionless_item.mime_type.as_deref(), Some("image/png"));

    // Plain JSON falls back to extension inference when magic bytes do not match.
    let json_path = dir.join("config.json");
    std::fs::write(&json_path, br#"{"ok":true}"#).expect("write json");
    let json_item = path_to_picked_item(&json_path);
    assert_eq!(json_item.mime_type.as_deref(), Some("application/json"));

    let _ = std::fs::remove_dir_all(&dir);
}
